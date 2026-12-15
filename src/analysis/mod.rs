//! Analysis engine: decides whether a command line is critical and builds a
//! human explanation ("what it does"), a simulation ("what would happen"),
//! warnings and tips.

pub mod delete;
pub mod disk;
pub mod files;
pub mod firewall;
pub mod misc;
pub mod network;
pub mod packages;
pub mod services;

use std::cell::OnceCell;
use std::path::PathBuf;

use crate::config::{Config, CustomRule};
use crate::util::{self, SshInfo};
use crate::{tr, trf};

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Risk {
    Low = 1,
    Medium = 2,
    High = 3,
    Critical = 4,
}

impl Risk {
    pub fn parse(s: &str) -> Option<Risk> {
        match s.trim().to_lowercase().as_str() {
            "low" | "bajo" => Some(Risk::Low),
            "medium" | "medio" => Some(Risk::Medium),
            "high" | "alto" => Some(Risk::High),
            "critical" | "critico" | "crítico" => Some(Risk::Critical),
            _ => None,
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            Risk::Low => "low",
            Risk::Medium => "medium",
            Risk::High => "high",
            Risk::Critical => "critical",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Risk::Low => tr!("LOW RISK", "RIESGO BAJO"),
            Risk::Medium => tr!("MEDIUM RISK", "RIESGO MEDIO"),
            Risk::High => tr!("HIGH RISK", "RIESGO ALTO"),
            Risk::Critical => tr!("CRITICAL RISK", "RIESGO CRÍTICO"),
        }
    }

    /// ANSI color code used for the card of this risk level.
    pub fn color(self) -> &'static str {
        match self {
            Risk::Low => "1;96",
            Risk::Medium => "1;93",
            Risk::High => "1;38;5;208",
            Risk::Critical => "1;91",
        }
    }

    /// Five-segment meter: ■■■□□
    pub fn meter(self) -> String {
        let n = self as usize + 1; // low=2 .. critical=5
        let (on, off) = if crate::ui::uni() { ("■", "□") } else { ("#", ".") };
        format!("{}{}", on.repeat(n), off.repeat(5 - n))
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tone {
    Normal,
    Bad,
    Good,
    Muted,
    Warn,
}

#[derive(Clone, Debug)]
pub struct Effect {
    pub indent: usize,
    pub tone: Tone,
    pub text: String,
}

#[derive(Clone, Debug, Default)]
pub struct TrashPlan {
    pub targets: Vec<PathBuf>,
}

#[derive(Clone, Debug)]
pub struct Analysis {
    pub category: String,
    pub risk: Risk,
    pub action: String,
    pub summary: Vec<String>,
    pub effects: Vec<Effect>,
    pub warnings: Vec<String>,
    pub tips: Vec<String>,
    pub trash: Option<TrashPlan>,
}

impl Analysis {
    pub fn new(category: &str, risk: Risk, action: impl Into<String>) -> Analysis {
        Analysis {
            category: category.to_string(),
            risk,
            action: action.into(),
            summary: Vec::new(),
            effects: Vec::new(),
            warnings: Vec::new(),
            tips: Vec::new(),
            trash: None,
        }
    }

    pub fn summary(&mut self, s: impl Into<String>) -> &mut Self {
        self.summary.push(s.into());
        self
    }

    pub fn effect(&mut self, indent: usize, tone: Tone, s: impl Into<String>) -> &mut Self {
        self.effects.push(Effect { indent, tone, text: s.into() });
        self
    }

    pub fn warn(&mut self, s: impl Into<String>) -> &mut Self {
        let s = s.into();
        if !self.warnings.contains(&s) {
            self.warnings.push(s);
        }
        self
    }

    pub fn tip(&mut self, s: impl Into<String>) -> &mut Self {
        let s = s.into();
        if !self.tips.contains(&s) {
            self.tips.push(s);
        }
        self
    }

    pub fn raise(&mut self, r: Risk) -> &mut Self {
        if r > self.risk {
            self.risk = r;
        }
        self
    }
}

/// Result of a specific analyzer.
pub enum Verdict {
    /// Read-only or harmless invocation: run without asking.
    Safe,
    /// Critical action: ask for confirmation.
    Risky(Analysis),
    /// The analyzer does not know this command: use the generic warning.
    Unknown,
}

/// Everything an analyzer may need.
pub struct Ctx<'a> {
    pub cfg: &'a Config,
    /// Command name as typed (basename).
    pub name: String,
    pub args: Vec<String>,
    /// Invoked through sudo.
    pub sudo: bool,
    /// The command would run as root.
    pub as_root: bool,
    ssh: OnceCell<Option<SshInfo>>,
    ssh_iface: OnceCell<Option<String>>,
}

impl<'a> Ctx<'a> {
    pub fn new(cfg: &'a Config, name: &str, args: Vec<String>, sudo: bool, as_root: bool) -> Ctx<'a> {
        Ctx {
            cfg,
            name: name.to_string(),
            args,
            sudo,
            as_root,
            ssh: OnceCell::new(),
            ssh_iface: OnceCell::new(),
        }
    }

    /// SSH session of the user (only when lock-out checks are enabled).
    pub fn ssh(&self) -> Option<&SshInfo> {
        self.ssh
            .get_or_init(|| if self.cfg.general.ssh_lockout_check { util::ssh_session() } else { None })
            .as_ref()
    }

    /// Network interface carrying the SSH session.
    pub fn ssh_iface(&self) -> Option<&str> {
        self.ssh_iface
            .get_or_init(|| self.ssh().and_then(util::ssh_interface))
            .as_deref()
    }

    /// Standard SSH lock-out warning.
    pub fn lockout_warning(&self, a: &mut Analysis) {
        if let Some(s) = self.ssh() {
            a.raise(Risk::Critical);
            a.warn(trf!(
                "You are connected through SSH (from {} to port {}). This change can cut your session and leave you LOCKED OUT of the server.",
                "Estás conectado por SSH (desde {} al puerto {}). Este cambio puede cortar tu sesión y DEJARTE SIN ACCESO al servidor.",
                s.client_ip,
                s.server_port
            ));
            a.tip(tr!(
                "Make sure you have an alternative access (console, IPMI/iLO, KVM) or schedule an automatic rollback, e.g.: `sudo shutdown -r +5` before the change and `sudo shutdown -c` after verifying.",
                "Asegúrate de tener un acceso alternativo (consola, IPMI/iLO, KVM) o programa una vuelta atrás automática, p. ej.: `sudo shutdown -r +5` antes del cambio y `sudo shutdown -c` tras comprobarlo."
            ));
        }
    }

    pub fn needs_root_note(&self, a: &mut Analysis) {
        if !self.as_root {
            a.tip(tr!(
                "You are not root: the command will probably fail with \"permission denied\" unless you use sudo.",
                "No eres root: probablemente el comando fallará con \"permiso denegado\" salvo que uses sudo."
            ));
        }
    }
}

/// Localized name of a category.
pub fn category_label(key: &str) -> String {
    let s = match key {
        "delete" => tr!("Deletion", "Eliminación"),
        "firewall" => tr!("Firewall", "Cortafuegos"),
        "network" => tr!("Network", "Red"),
        "packages" => tr!("Packages", "Paquetes"),
        "services" => tr!("Services", "Servicios"),
        "power" => tr!("Power", "Energía"),
        "disk" => tr!("Disks & filesystems", "Discos y sistemas de ficheros"),
        "permissions" => tr!("Permissions", "Permisos"),
        "users" => tr!("Users & groups", "Usuarios y grupos"),
        "processes" => tr!("Processes", "Procesos"),
        "overwrite" => tr!("Overwrite / move", "Sobrescritura / movimiento"),
        "config" => tr!("Configuration files", "Ficheros de configuración"),
        "cron" => tr!("Scheduled tasks", "Tareas programadas"),
        "containers" => tr!("Containers & VMs", "Contenedores y VMs"),
        "system" => tr!("System / kernel", "Sistema / kernel"),
        "custom" => tr!("Custom rule", "Regla personalizada"),
        other => return other.to_string(),
    };
    s.to_string()
}

/// Runs the analysis for a command. `None` means "run without asking".
pub fn analyze(ctx: &Ctx) -> Option<Analysis> {
    let cfg = ctx.cfg;
    let category = cfg.category_of(&ctx.name).map(|s| s.to_string());

    let mut result: Option<Analysis> = match category.as_deref() {
        None => None,
        Some(cat) => {
            let verdict = match cat {
                "delete" => delete::analyze(ctx),
                "firewall" => firewall::analyze(ctx),
                "network" => network::analyze(ctx),
                "packages" => packages::analyze(ctx),
                "services" => services::analyze(ctx),
                "power" => misc::power(ctx),
                "disk" => disk::analyze(ctx),
                "permissions" => files::permissions(ctx),
                "users" => misc::users(ctx),
                "processes" => misc::processes(ctx),
                "overwrite" => files::overwrite(ctx),
                "config" => files::config_edit(ctx),
                "cron" => misc::cron(ctx),
                "containers" => misc::containers(ctx),
                "system" => misc::system(ctx),
                _ => Verdict::Unknown,
            };
            match verdict {
                Verdict::Safe => None,
                Verdict::Risky(a) => Some(a),
                Verdict::Unknown => {
                    // A command listed in a category without a specific analyzer
                    // (for example added by the administrator). Help requests and
                    // version queries are always allowed.
                    if is_info_request(&ctx.args) {
                        None
                    } else {
                        Some(misc::generic(ctx, cat))
                    }
                }
            }
        }
    };

    for rule in cfg.custom_rules_for(&ctx.name) {
        if custom_matches(rule, &ctx.args) {
            let risk = Risk::parse(&rule.risk).unwrap_or(Risk::High);
            let msg = if crate::i18n::is_es() && !rule.message_es.is_empty() {
                rule.message_es.clone()
            } else if !rule.message_en.is_empty() {
                rule.message_en.clone()
            } else {
                rule.message_es.clone()
            };
            match result.as_mut() {
                Some(a) => {
                    a.raise(risk);
                    if !msg.is_empty() {
                        a.warn(msg);
                    }
                }
                None => {
                    let mut a = misc::generic(ctx, "custom");
                    a.risk = risk;
                    if !msg.is_empty() {
                        a.summary = vec![msg];
                    }
                    result = Some(a);
                }
            }
        }
    }

    match result {
        Some(a) if a.risk >= cfg.min_risk() => Some(a),
        _ => None,
    }
}

fn is_info_request(args: &[String]) -> bool {
    args.len() == 1 && matches!(args[0].as_str(), "--help" | "-h" | "--version" | "-V" | "help" | "version")
}

/// A custom rule matches when it has no subcommands, or when the first
/// non-option argument equals the first word of a subcommand and every other
/// word of the subcommand appears in the arguments.
pub fn custom_matches(rule: &CustomRule, args: &[String]) -> bool {
    if rule.subcommands.is_empty() {
        return true;
    }
    let first = args.iter().find(|a| !a.starts_with('-'));
    rule.subcommands.iter().any(|sub| {
        let words: Vec<&str> = sub.split_whitespace().collect();
        match (words.first(), first) {
            (Some(w0), Some(f)) if w0 == f => words[1..].iter().all(|w| args.iter().any(|a| a == w)),
            (None, _) => true,
            _ => false,
        }
    })
}

/// Joins words for display.
pub fn join_cmd(name: &str, args: &[String]) -> String {
    let mut s = util::shell_quote(name);
    for a in args {
        s.push(' ');
        s.push_str(&util::shell_quote(a));
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rule(subs: &[&str]) -> CustomRule {
        CustomRule {
            command: "git".into(),
            subcommands: subs.iter().map(|s| s.to_string()).collect(),
            risk: "high".into(),
            message_en: "x".into(),
            message_es: String::new(),
        }
    }

    #[test]
    fn custom_rule_matching() {
        let args = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert!(custom_matches(&rule(&["push --force"]), &args(&["push", "origin", "--force"])));
        assert!(!custom_matches(&rule(&["push --force"]), &args(&["push", "origin"])));
        assert!(custom_matches(&rule(&["clean"]), &args(&["clean", "-fdx"])));
        assert!(custom_matches(&rule(&[]), &args(&["status"])));
        assert!(!custom_matches(&rule(&["reset --hard"]), &args(&["status"])));
    }
}
