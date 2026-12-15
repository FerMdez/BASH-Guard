//! Master configuration (`/etc/bash-guard/config.toml`).
//!
//! The file is parsed with serde for reading and edited with `toml_edit` for
//! writing, so user comments and layout are preserved by `config set`,
//! `lang`, `rules add`, etc.

use std::collections::BTreeMap;
use std::io::Write;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::analysis::Risk;
use crate::i18n::{self, Lang};
use crate::util;
use crate::{tr, trf};

pub const DEFAULT_PATH: &str = "/etc/bash-guard/config.toml";
pub const TEMPLATE: &str = include_str!("../packaging/config/config.toml");

/// Path of the master configuration (overridable with BASH_GUARD_CONFIG for testing).
pub fn path() -> PathBuf {
    match std::env::var_os("BASH_GUARD_CONFIG") {
        Some(p) if !p.is_empty() => PathBuf::from(p),
        _ => PathBuf::from(DEFAULT_PATH),
    }
}

#[derive(Deserialize, Serialize, Clone, Debug)]
#[serde(default, deny_unknown_fields)]
pub struct General {
    pub enabled: bool,
    pub language: String,
    pub color: String,
    pub unicode: bool,
    pub min_risk: String,
    pub prompt_timeout: u64,
    pub allow_bypass: bool,
    pub ssh_lockout_check: bool,
}

impl Default for General {
    fn default() -> Self {
        General {
            enabled: true,
            language: "en".into(),
            color: "auto".into(),
            unicode: true,
            min_risk: "low".into(),
            prompt_timeout: 0,
            allow_bypass: true,
            ssh_lockout_check: true,
        }
    }
}

#[derive(Deserialize, Serialize, Clone, Debug)]
#[serde(default, deny_unknown_fields)]
pub struct TrashCfg {
    pub enabled: bool,
    pub dir: String,
    pub retention_days: u64,
    pub max_item_size_mb: u64,
}

impl Default for TrashCfg {
    fn default() -> Self {
        TrashCfg {
            enabled: true,
            dir: "/var/lib/bash-guard/trash".into(),
            retention_days: 30,
            max_item_size_mb: 0,
        }
    }
}

#[derive(Deserialize, Serialize, Clone, Debug)]
#[serde(default, deny_unknown_fields)]
pub struct Audit {
    pub syslog: bool,
}

impl Default for Audit {
    fn default() -> Self {
        Audit { syslog: true }
    }
}

#[derive(Deserialize, Serialize, Clone, Debug, Default)]
#[serde(default, deny_unknown_fields)]
pub struct Rules {
    pub protected_paths: Vec<String>,
    pub critical_config_paths: Vec<String>,
    pub ignore_paths: Vec<String>,
    pub essential_packages: Vec<String>,
    pub critical_services: Vec<String>,
}

#[derive(Deserialize, Serialize, Clone, Debug)]
#[serde(default, deny_unknown_fields)]
pub struct Category {
    pub enabled: bool,
    pub commands: Vec<String>,
}

impl Default for Category {
    fn default() -> Self {
        Category { enabled: true, commands: Vec::new() }
    }
}

#[derive(Deserialize, Serialize, Clone, Debug, Default)]
#[serde(default, deny_unknown_fields)]
pub struct CustomRule {
    pub command: String,
    pub subcommands: Vec<String>,
    pub risk: String,
    pub message_en: String,
    pub message_es: String,
}

#[derive(Deserialize, Serialize, Clone, Debug)]
#[serde(default = "Config::empty", deny_unknown_fields)]
pub struct Config {
    pub general: General,
    pub trash: TrashCfg,
    pub audit: Audit,
    pub rules: Rules,
    pub categories: BTreeMap<String, Category>,
    pub custom: Vec<CustomRule>,
}

impl Default for Config {
    /// Defaults are exactly the shipped template.
    fn default() -> Self {
        toml::from_str(TEMPLATE).expect("embedded configuration template must be valid")
    }
}

impl Config {
    /// Base value used by serde for missing sections (no recursion into the template).
    fn empty() -> Config {
        Config {
            general: General::default(),
            trash: TrashCfg::default(),
            audit: Audit::default(),
            rules: Rules::default(),
            categories: BTreeMap::new(),
            custom: Vec::new(),
        }
    }
}

/// Fills keys missing in the user's file with the template values:
/// every missing key of [general], [trash], [audit] and [rules], and the whole
/// [categories] table when it is absent. (Removing a single category does
/// not bring it back: use `enabled = false` to switch one off.)
fn merge_template(user: &mut toml::Table) {
    let Ok(tpl) = TEMPLATE.parse::<toml::Table>() else { return };
    for sec in ["general", "trash", "audit", "rules"] {
        let Some(toml::Value::Table(tsec)) = tpl.get(sec) else { continue };
        let entry = user.entry(sec.to_string()).or_insert_with(|| toml::Value::Table(toml::Table::new()));
        if let toml::Value::Table(usec) = entry {
            for (k, v) in tsec {
                if !usec.contains_key(k) {
                    usec.insert(k.clone(), v.clone());
                }
            }
        }
    }
    if !user.contains_key("categories") {
        if let Some(c) = tpl.get("categories") {
            user.insert("categories".into(), c.clone());
        }
    }
}

/// Result of loading: the effective configuration plus a load error, if any.
pub struct Loaded {
    pub cfg: Config,
    pub error: Option<String>,
    pub exists: bool,
}

pub fn load() -> Loaded {
    let p = path();
    match std::fs::read_to_string(&p) {
        Ok(text) => match parse(&text) {
            Ok(cfg) => Loaded { cfg, error: None, exists: true },
            Err(e) => {
                let mut cfg = Config::default();
                // Keep the user's language even when the file is broken, if readable.
                if let Some(l) = sniff_language(&text) {
                    cfg.general.language = l.code().into();
                }
                Loaded { cfg, error: Some(e), exists: true }
            }
        },
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            let mut cfg = Config::default();
            cfg.general.language = i18n::detect_system_lang().code().into();
            Loaded { cfg, error: None, exists: false }
        }
        Err(e) => Loaded { cfg: Config::default(), error: Some(e.to_string()), exists: true },
    }
}

fn sniff_language(text: &str) -> Option<Lang> {
    for line in text.lines() {
        let l = line.trim();
        if let Some(rest) = l.strip_prefix("language") {
            let v = rest.trim_start().strip_prefix('=')?.trim().trim_matches('"');
            return Lang::parse(v);
        }
    }
    None
}

/// Parses and validates a configuration text.
pub fn parse(text: &str) -> Result<Config, String> {
    let mut table: toml::Table = text.parse().map_err(|e: toml::de::Error| e.to_string())?;
    merge_template(&mut table);
    let cfg: Config = toml::Value::Table(table).try_into().map_err(|e: toml::de::Error| e.to_string())?;
    let problems = validate(&cfg);
    if problems.is_empty() {
        Ok(cfg)
    } else {
        Err(problems.join("\n"))
    }
}

pub fn validate(cfg: &Config) -> Vec<String> {
    let mut p = Vec::new();
    if Lang::parse(&cfg.general.language).is_none() {
        p.push(trf!(
            "general.language: unknown language \"{}\" (use \"en\" or \"es\")",
            "general.language: idioma desconocido \"{}\" (usa \"en\" o \"es\")",
            cfg.general.language
        ));
    }
    if !["auto", "always", "never"].contains(&cfg.general.color.as_str()) {
        p.push(trf!(
            "general.color: \"{}\" is not valid (auto, always, never)",
            "general.color: \"{}\" no es válido (auto, always, never)",
            cfg.general.color
        ));
    }
    if Risk::parse(&cfg.general.min_risk).is_none() {
        p.push(trf!(
            "general.min_risk: \"{}\" is not valid (low, medium, high, critical)",
            "general.min_risk: \"{}\" no es válido (low, medium, high, critical)",
            cfg.general.min_risk
        ));
    }
    if !cfg.trash.dir.starts_with('/') {
        p.push(tr!("trash.dir must be an absolute path", "trash.dir debe ser una ruta absoluta").into());
    }
    for (name, cat) in &cfg.categories {
        for c in &cat.commands {
            if !valid_command_name(c) {
                p.push(trf!(
                    "categories.{}: invalid command name \"{}\"",
                    "categories.{}: nombre de comando no válido \"{}\"",
                    name,
                    c
                ));
            }
        }
    }
    for (i, r) in cfg.custom.iter().enumerate() {
        if !valid_command_name(&r.command) {
            p.push(trf!(
                "custom[{}]: invalid command \"{}\"",
                "custom[{}]: comando no válido \"{}\"",
                i + 1,
                r.command
            ));
        }
        if !r.risk.is_empty() && Risk::parse(&r.risk).is_none() {
            p.push(trf!(
                "custom[{}]: invalid risk \"{}\"",
                "custom[{}]: riesgo no válido \"{}\"",
                i + 1,
                r.risk
            ));
        }
    }
    p
}

/// Command names (or globs) allowed in the configuration.
pub fn valid_command_name(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 64
        && s.chars().all(|c| c.is_ascii_alphanumeric() || "._+-*?[]".contains(c))
}

impl Config {
    pub fn lang(&self) -> Lang {
        Lang::parse(&self.general.language).unwrap_or(Lang::En)
    }

    pub fn min_risk(&self) -> Risk {
        Risk::parse(&self.general.min_risk).unwrap_or(Risk::Low)
    }

    /// Category key that guards a command name, if any (first enabled match).
    pub fn category_of(&self, name: &str) -> Option<&str> {
        // Exact names win over glob patterns.
        for (key, cat) in &self.categories {
            if cat.enabled && cat.commands.iter().any(|c| c == name) {
                return Some(key.as_str());
            }
        }
        for (key, cat) in &self.categories {
            if cat.enabled
                && cat
                    .commands
                    .iter()
                    .any(|c| util::has_glob_chars(c) && util::glob_match(c, name, false))
            {
                return Some(key.as_str());
            }
        }
        None
    }

    pub fn custom_rules_for<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a CustomRule> + 'a {
        self.custom.iter().filter(move |r| {
            r.command == name || (util::has_glob_chars(&r.command) && util::glob_match(&r.command, name, false))
        })
    }

    /// All command names / patterns that wake bash-guard up.
    pub fn watched(&self) -> (Vec<String>, Vec<String>) {
        let mut exact = Vec::new();
        let mut globs = Vec::new();
        let all = self
            .categories
            .values()
            .filter(|c| c.enabled)
            .flat_map(|c| c.commands.iter())
            .chain(self.custom.iter().map(|r| &r.command));
        for c in all {
            if !valid_command_name(c) {
                continue;
            }
            if util::has_glob_chars(c) {
                if !globs.contains(c) {
                    globs.push(c.clone());
                }
            } else if !exact.contains(c) {
                exact.push(c.clone());
            }
        }
        (exact, globs)
    }

    pub fn is_protected(&self, p: &Path) -> bool {
        let s = p.to_string_lossy();
        self.rules.protected_paths.iter().any(|pp| {
            let pp = pp.trim_end_matches('/');
            let pp = if pp.is_empty() { "/" } else { pp };
            s == pp
        }) || home_dirs_root(p)
    }

    pub fn is_critical_config(&self, p: &Path) -> bool {
        self.rules
            .critical_config_paths
            .iter()
            .any(|c| util::is_under(p, Path::new(c.trim_end_matches('/'))) && !c.is_empty())
    }

    pub fn is_ignored(&self, p: &Path) -> bool {
        let s = p.to_string_lossy();
        self.rules.ignore_paths.iter().any(|g| util::glob_match(g, &s, false))
    }

    pub fn is_essential_package(&self, name: &str) -> bool {
        let base = name.split(':').next().unwrap_or(name);
        self.rules.essential_packages.iter().any(|p| p == base)
    }

    pub fn is_critical_service(&self, unit: &str) -> bool {
        let base = unit.trim_end_matches(".service").trim_end_matches(".socket");
        self.rules.critical_services.iter().any(|s| s == base)
    }
}

/// A user's home directory itself (e.g. /home/alice) is also protected.
fn home_dirs_root(p: &Path) -> bool {
    if let Some(parent) = p.parent() {
        if parent == Path::new("/home") {
            return true;
        }
    }
    if let Ok(h) = std::env::var("HOME") {
        if h.len() > 1 && p == Path::new(&h) {
            return true;
        }
    }
    false
}

// ---------------------------------------------------------------------------
// Writing (comment-preserving)
// ---------------------------------------------------------------------------

pub fn read_document() -> Result<toml_edit::DocumentMut, String> {
    let p = path();
    let text = match std::fs::read_to_string(&p) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => TEMPLATE.to_string(),
        Err(e) => return Err(e.to_string()),
    };
    text.parse::<toml_edit::DocumentMut>().map_err(|e| e.to_string())
}

/// Validates and atomically writes a document to the master configuration file.
pub fn write_document(doc: &toml_edit::DocumentMut) -> Result<(), String> {
    let text = doc.to_string();
    parse(&text)?;
    write_text(&text)
}

pub fn write_text(text: &str) -> Result<(), String> {
    let p = path();
    let dir = p.parent().unwrap_or(Path::new("/"));
    std::fs::create_dir_all(dir).map_err(|e| perm_hint(&e))?;
    let tmp = dir.join(format!(".config.toml.{}.tmp", std::process::id()));
    let res = (|| -> std::io::Result<()> {
        let mut f = std::fs::File::create(&tmp)?;
        f.write_all(text.as_bytes())?;
        f.sync_all()?;
        std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o644))?;
        std::fs::rename(&tmp, &p)?;
        Ok(())
    })();
    if let Err(e) = res {
        let _ = std::fs::remove_file(&tmp);
        return Err(perm_hint(&e));
    }
    Ok(())
}

fn perm_hint(e: &std::io::Error) -> String {
    if e.kind() == std::io::ErrorKind::PermissionDenied {
        trf!(
            "permission denied writing {} (run it with sudo)",
            "permiso denegado al escribir {} (ejecútalo con sudo)",
            path().display()
        )
    } else {
        e.to_string()
    }
}

/// Template with the language preset (used by the installer and `config reset`).
pub fn template_with_lang(lang: Lang) -> String {
    TEMPLATE.replacen("language = \"en\"", &format!("language = \"{}\"", lang.code()), 1)
}

/// Navigates a dotted key ("trash.retention_days") in a document.
pub fn get_item<'a>(doc: &'a toml_edit::DocumentMut, key: &str) -> Option<&'a toml_edit::Item> {
    let mut item = doc.as_item();
    for part in key.split('.') {
        item = item.get(part)?;
    }
    Some(item)
}

/// Sets a dotted key, converting `raw` according to the type of the existing
/// value (or of the default configuration when the key is absent).
pub fn set_value(doc: &mut toml_edit::DocumentMut, key: &str, raw: &str) -> Result<(), String> {
    let parts: Vec<&str> = key.split('.').collect();
    if parts.len() < 2 || parts.iter().any(|p| p.is_empty()) {
        return Err(trf!("invalid key \"{}\"", "clave no válida \"{}\"", key));
    }
    let template: toml_edit::DocumentMut = TEMPLATE.parse().map_err(|e: toml_edit::TomlError| e.to_string())?;
    let reference = get_item(doc, key)
        .and_then(|i| i.as_value().cloned())
        .or_else(|| get_item(&template, key).and_then(|i| i.as_value().cloned()));
    let Some(reference) = reference else {
        return Err(trf!(
            "unknown key \"{}\" (see: bash-guard config show)",
            "clave desconocida \"{}\" (ver: bash-guard config show)",
            key
        ));
    };
    let value: toml_edit::Value = match reference {
        toml_edit::Value::Boolean(_) => match raw.trim().to_lowercase().as_str() {
            "true" | "yes" | "on" | "1" | "si" | "sí" => true.into(),
            "false" | "no" | "off" | "0" => false.into(),
            _ => return Err(trf!("\"{}\" is not a boolean (true/false)", "\"{}\" no es un booleano (true/false)", raw)),
        },
        toml_edit::Value::Integer(_) => {
            let n: i64 = raw
                .trim()
                .parse()
                .map_err(|_| trf!("\"{}\" is not a number", "\"{}\" no es un número", raw))?;
            if n < 0 {
                return Err(tr!("the value cannot be negative", "el valor no puede ser negativo").into());
            }
            n.into()
        }
        toml_edit::Value::Array(_) => {
            let t = raw.trim();
            if t.starts_with('[') {
                let d: toml_edit::DocumentMut = format!("v = {}", t).parse().map_err(|e: toml_edit::TomlError| e.to_string())?;
                d["v"].as_value().cloned().ok_or_else(|| "invalid array".to_string())?
            } else {
                let mut arr = toml_edit::Array::new();
                for s in t.split(',').map(str::trim).filter(|s| !s.is_empty()) {
                    arr.push(s);
                }
                toml_edit::Value::Array(arr)
            }
        }
        _ => raw.trim().into(),
    };
    // Walk/create tables.
    let mut table = doc.as_table_mut();
    for part in &parts[..parts.len() - 1] {
        if !table.contains_key(part) {
            table.insert(part, toml_edit::Item::Table(toml_edit::Table::new()));
        }
        table = table
            .get_mut(part)
            .and_then(|i| i.as_table_mut())
            .ok_or_else(|| trf!("\"{}\" is not a section", "\"{}\" no es una sección", part))?;
    }
    let last = parts[parts.len() - 1];
    match table.get_mut(last) {
        Some(item) if item.is_value() => {
            // Keep the original decoration (comments / spacing).
            let decor = item.as_value().map(|v| v.decor().clone());
            let mut v = value;
            if let Some(d) = decor {
                *v.decor_mut() = d;
            }
            *item = toml_edit::Item::Value(v);
        }
        _ => {
            table.insert(last, toml_edit::Item::Value(value));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn template_is_valid() {
        let c = Config::default();
        assert!(validate(&c).is_empty(), "{:?}", validate(&c));
        assert_eq!(c.trash.retention_days, 30);
        assert_eq!(c.category_of("rm"), Some("delete"));
        assert_eq!(c.category_of("mkfs.ext4"), Some("disk"));
        assert_eq!(c.category_of("ls"), None);
    }

    #[test]
    fn set_preserves_comments() {
        let mut doc: toml_edit::DocumentMut = TEMPLATE.parse().unwrap();
        set_value(&mut doc, "trash.retention_days", "15").unwrap();
        set_value(&mut doc, "general.language", "es").unwrap();
        let s = doc.to_string();
        assert!(s.contains("retention_days = 15"));
        assert!(s.contains("language = \"es\""));
        assert!(s.contains("# Days an item stays"));
        assert!(parse(&s).is_ok());
        assert!(set_value(&mut doc, "trash.retention_days", "abc").is_err());
        assert!(set_value(&mut doc, "nope.key", "1").is_err());
    }

    #[test]
    fn partial_file_gets_defaults() {
        let c = parse("[general]\nlanguage = \"es\"\n[trash]\nretention_days = 7\n").unwrap();
        assert_eq!(c.lang(), Lang::Es);
        assert_eq!(c.trash.retention_days, 7);
        assert_eq!(c.trash.dir, "/var/lib/bash-guard/trash");
        assert!(c.category_of("rm").is_some());
        assert!(!c.rules.protected_paths.is_empty());
        assert!(parse("[general]\nbogus = 1\n").is_err());
    }

    #[test]
    fn lang_template() {
        let t = template_with_lang(Lang::Es);
        assert_eq!(parse(&t).unwrap().lang(), Lang::Es);
    }

    #[test]
    fn protected() {
        let c = Config::default();
        assert!(c.is_protected(Path::new("/etc")));
        assert!(c.is_protected(Path::new("/home/alice")));
        assert!(!c.is_protected(Path::new("/etc/hosts")));
        assert!(c.is_critical_config(Path::new("/etc/hosts")));
    }
}
