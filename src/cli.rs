//! Command-line interface of the `bash-guard` master command.

/// Hidden `__install` command used by the Debian postinst script:
/// creates the master configuration (language detected from the system)
/// if it does not exist yet, and prepares the trash directory.
fn cmd_install() -> i32 {
    let p = config::path();
    let mut code = 0;
    if !p.exists() {
        let lang = i18n::detect_system_lang();
        match config::write_text(&config::template_with_lang(lang)) {
            Ok(()) => println!("bash-guard: created {} (language: {})", p.display(), lang.code()),
            Err(e) => {
                eprintln!("bash-guard: cannot create {}: {}", p.display(), e);
                code = 1;
            }
        }
    } else {
        match std::fs::read_to_string(&p).map(|t| config::parse(&t)) {
            Ok(Ok(_)) => println!("bash-guard: keeping existing {}", p.display()),
            Ok(Err(e)) => eprintln!("bash-guard: WARNING, {} has errors: {}", p.display(), e.lines().next().unwrap_or("")),
            Err(e) => eprintln!("bash-guard: cannot read {}: {}", p.display(), e),
        }
    }
    let cfg = config::load().cfg;
    match trash::setup(&cfg) {
        Ok(d) => println!("bash-guard: trash directory {}", d.display()),
        Err(e) => {
            eprintln!("bash-guard: cannot create the trash directory: {}", e);
            code = 1;
        }
    }
    code
}

use std::io::Write;
use std::path::Path;
use std::process::Command;

use crate::analysis::{self, category_label, Ctx, Risk};
use crate::args::shell_split;
use crate::config::{self, Config};
use crate::i18n::{self, Lang};
use crate::render::{self, Mode};
use crate::ui::{self, bold, cyan, dim, gray, green, magenta, red, sym, yellow, Out, Sym};
use crate::{guard, shell, trash, util};
use crate::{tr, trf};

pub const VERSION: &str = env!("CARGO_PKG_VERSION");
pub const AUTHOR: &str = "Fernando Méndez Torrubiano";
pub const WEBSITE: &str = "https://fermdez.net/";

/// Loads the configuration, sets language and colors for stdout output.
fn setup() -> (Config, Option<String>, bool) {
    let l = config::load();
    i18n::set_lang(l.cfg.lang());
    ui::configure(&l.cfg.general.color, l.cfg.general.unicode, ui::is_tty(1));
    (l.cfg, l.error, l.exists)
}

fn config_error_banner(out: &mut Out, err: &Option<String>) {
    if let Some(e) = err {
        ui::warn_line(
            out,
            &trf!(
                "The configuration file has errors; defaults are being used. Run `bash-guard config validate`. ({})",
                "El fichero de configuración tiene errores; se usan los valores por defecto. Ejecuta `bash-guard config validate`. ({})",
                e.lines().next().unwrap_or("")
            ),
        );
        out.blank();
    }
}

pub fn run(args: Vec<String>) -> i32 {
    let first = args.first().map(|s| s.as_str()).unwrap_or("");
    let rest: Vec<String> = args.iter().skip(1).cloned().collect();
    match first {
        // Hot path used by the shell hook: keep it first.
        "check" => cmd_check(rest),
        "" | "-h" | "--help" | "help" => {
            let (_c, err, _) = setup();
            let topic = rest.first().cloned();
            let mut out = Out::stdout();
            config_error_banner(&mut out, &err);
            help(&mut out, topic.as_deref());
            0
        }
        "-V" | "--version" | "version" => {
            setup();
            println!("bash-guard {}", VERSION);
            println!("{} {}", tr!("Author:", "Autor:"), AUTHOR);
            println!("{} {}", tr!("Website:", "Web:"), WEBSITE);
            0
        }
        "init" => cmd_init(rest),
        "status" => cmd_status(),
        "explain" => cmd_explain(rest),
        "rules" => cmd_rules(rest),
        "trash" => cmd_trash(rest),
        "config" => cmd_config(rest),
        "lang" | "language" | "idioma" => cmd_lang(rest),
        "enable" => cmd_enable(true),
        "disable" => cmd_disable(rest),
        "reload" => cmd_reload(),
        "__complete" => cmd_complete(rest),
        "__install" => cmd_install(),
        other => {
            let (_c, _e, _) = setup();
            let mut out = Out::stderr();
            ui::err_line(
                &mut out,
                &trf!(
                    "Unknown command \"{}\". See `bash-guard help`.",
                    "Comando desconocido \"{}\". Consulta `bash-guard help`.",
                    other
                ),
            );
            2
        }
    }
}

// ---------------------------------------------------------------------------
// help
// ---------------------------------------------------------------------------

fn h_section(out: &mut Out, title: &str) {
    out.line(format!("  {}", bold(&yellow(title))));
}

fn h_cmd(out: &mut Out, cmd: &str, desc: &str) {
    let width = out.width.saturating_sub(4);
    let col = 34;
    let cmd_s = cyan(cmd);
    if ui::visible_width(cmd) + 4 >= col {
        out.line(format!("    {}", cmd_s));
        for l in ui::wrap(desc, width.saturating_sub(col)) {
            out.line(format!("{}{}", " ".repeat(col), l));
        }
    } else {
        let lines = ui::wrap(desc, width.saturating_sub(col));
        for (i, l) in lines.iter().enumerate() {
            if i == 0 {
                out.line(format!("    {}{}", ui::pad(&cmd_s, col - 4), l));
            } else {
                out.line(format!("{}{}", " ".repeat(col), l));
            }
        }
    }
}

fn h_text(out: &mut Out, text: &str) {
    for l in ui::wrap(text, out.width.saturating_sub(6)) {
        out.line(format!("    {}", l));
    }
}

fn help(out: &mut Out, topic: Option<&str>) {
    match topic {
        Some("trash") | Some("papelera") => return help_trash(out),
        Some("config") => return help_config(out),
        Some("rules") | Some("reglas") => return help_rules(out),
        _ => {}
    }
    let logo = [
        "   _               _                                   _ ",
        "  | |__   __ _ ___| |__         __ _ _   _  __ _ _ __ __| |",
        "  | '_ \\ / _` / __| '_ \\ _____ / _` | | | |/ _` | '__/ _` |",
        "  | |_) | (_| \\__ \\ | | |_____| (_| | |_| | (_| | | | (_| |",
        "  |_.__/ \\__,_|___/_| |_|      \\__, |\\__,_|\\__,_|_|  \\__,_|",
        "                               |___/                       ",
    ];
    out.blank();
    if out.width >= 62 {
        for l in logo {
            out.line(cyan(l));
        }
    } else {
        out.line(format!("  {} {}", cyan(sym(Sym::Shield)), bold(&cyan("bash-guard"))));
    }
    out.line(format!(
        "  {}  {}",
        gray(&format!("v{}", VERSION)),
        bold(tr!(
            "A safety net for critical commands on servers and NAS",
            "Una red de seguridad para comandos críticos en servidores y NAS"
        ))
    ));
    out.line(format!(
        "  {}",
        gray(&format!("{} {} · {}", tr!("by", "por"), AUTHOR, WEBSITE))
    ));
    out.blank();
    h_section(out, tr!("HOW IT WORKS", "CÓMO FUNCIONA"));
    h_text(out, tr!(
        "Once installed, bash-guard watches every interactive Bash session. When you type a critical command (rm, firewall or network changes, package removals, service stops, formatting disks, reboots...) and press ENTER, the command is NOT executed right away. Instead you get a card that explains exactly what it will do, a simulation of the consequences and a confirmation question:",
        "Una vez instalado, bash-guard vigila todas las sesiones interactivas de Bash. Cuando escribes un comando crítico (rm, cambios de cortafuegos o red, desinstalación de paquetes, parada de servicios, formateo de discos, reinicios...) y pulsas ENTER, el comando NO se ejecuta de inmediato. En su lugar aparece una tarjeta que explica exactamente qué hará, una simulación de las consecuencias y una pregunta de confirmación:"
    ));
    out.blank();
    let (y, n, t) = render::keys();
    out.line(format!("      {}  {}", green(&format!("[{}]", y)), tr!("run the command", "ejecutar el comando")));
    out.line(format!(
        "      {}  {}",
        red(&format!("[{}]", n.to_uppercase())),
        tr!("cancel everything (default: just press ENTER)", "cancelar todo (por defecto: basta con pulsar ENTER)")
    ));
    out.line(format!(
        "      {}  {}",
        magenta(&format!("[{}]", t)),
        tr!(
            "deletions only: move to the recycle bin instead of deleting",
            "solo borrados: mover a la papelera en vez de borrar"
        )
    ));
    out.blank();
    h_section(out, tr!("USAGE", "USO"));
    out.line(format!("    {} {}", bold("bash-guard"), cyan(tr!("<command> [options]", "<comando> [opciones]"))));
    out.blank();
    h_section(out, tr!("COMMANDS", "COMANDOS"));
    h_cmd(out, "help [trash|config|rules]", tr!("Show this help (or the help of a topic). Also -h, --help.", "Muestra esta ayuda (o la de un tema). También -h, --help."));
    h_cmd(out, "status", tr!("Protection state, configuration, trash and scheduled cleanup.", "Estado de la protección, configuración, papelera y limpieza programada."));
    h_cmd(out, "explain \"<command>\"", tr!("Analyse a command WITHOUT running it (dry run of the warning).", "Analiza un comando SIN ejecutarlo (ensayo del aviso)."));
    h_cmd(out, "rules [list|add|remove|enable|disable]", tr!("Show or customise which commands wake bash-guard up.", "Muestra o personaliza qué comandos despiertan a bash-guard."));
    h_cmd(out, "trash [list|restore|delete|empty|purge|info]", tr!("Manage the recycle bin. See `bash-guard help trash`.", "Gestiona la papelera. Ver `bash-guard help trash`."));
    h_cmd(out, "config [show|edit|get|set|path|validate|reset]", tr!("View or change the master configuration file.", "Ver o cambiar el fichero de configuración maestro."));
    h_cmd(out, "lang [en|es]", tr!("Show or change the language (English / Español).", "Muestra o cambia el idioma (English / Español)."));
    h_cmd(out, "enable | disable", tr!("Turn the protection on / off for the whole system.", "Activa / desactiva la protección en todo el sistema."));
    h_cmd(out, "reload", tr!("Reload the list of guarded commands in the current shell.", "Recarga la lista de comandos vigilados en la shell actual."));
    h_cmd(out, "version", tr!("Show the version. Also -V, --version.", "Muestra la versión. También -V, --version."));
    out.blank();
    h_section(out, tr!("SKIPPING THE CHECK", "SALTAR LA COMPROBACIÓN"));
    h_text(out, tr!(
        "Scripts, cron jobs and non-interactive shells are never affected. In an interactive shell you can deliberately skip one check with:",
        "Los scripts, tareas cron y shells no interactivas nunca se ven afectados. En una shell interactiva puedes saltarte deliberadamente una comprobación con:"
    ));
    out.line(format!("      {}   {}", cyan("command rm file.txt"), gray(tr!("(runs the real rm directly)", "(ejecuta el rm real directamente)"))));
    out.line(format!("      {}   {}", cyan("BASH_GUARD=off rm file.txt"), gray(tr!("(if general.allow_bypass = true)", "(si general.allow_bypass = true)"))));
    out.blank();
    h_section(out, tr!("FILES", "FICHEROS"));
    out.line(format!("    {}  {}", ui::pad(&cyan(config::DEFAULT_PATH), 40), tr!("master configuration", "configuración maestra")));
    out.line(format!("    {}  {}", ui::pad(&cyan("/var/lib/bash-guard/trash"), 40), tr!("recycle bin (default)", "papelera (por defecto)")));
    out.line(format!("    {}  {}", ui::pad(&cyan("journalctl -t bash-guard"), 40), tr!("audit log of every decision", "registro de auditoría de cada decisión")));
    out.blank();
    h_section(out, tr!("EXAMPLES", "EJEMPLOS"));
    h_cmd(out, "bash-guard explain \"rm -rf /var/www\"", tr!("what would happen?", "¿qué pasaría?"));
    h_cmd(out, "bash-guard trash list", tr!("what is in my trash?", "¿qué hay en mi papelera?"));
    h_cmd(out, "bash-guard trash restore 1", tr!("recover the most recent item", "recuperar el elemento más reciente"));
    h_cmd(out, "sudo bash-guard config set trash.retention_days 15", tr!("keep deleted items 15 days", "conservar los borrados 15 días"));
    h_cmd(out, "sudo bash-guard rules add packages composer", tr!("also guard `composer`", "vigilar también `composer`"));
    h_cmd(out, "sudo bash-guard lang es", tr!("switch to Spanish", "cambiar a español"));
    out.blank();
    out.line(format!("  {}", gray(tr!("Manual page: man bash-guard", "Página de manual: man bash-guard"))));
    out.blank();
}

fn help_trash(out: &mut Out) {
    ui::banner(out, tr!("recycle bin", "papelera de reciclaje"));
    h_text(out, tr!(
        "When you delete files or directories (rm, rmdir, unlink) bash-guard offers a third option: move them to the recycle bin instead of deleting them. Each user has a private folder inside the trash directory. Items are deleted for good automatically once they are older than trash.retention_days (30 by default) by a daily scheduled job (systemd timer, or cron when systemd is not available).",
        "Al borrar ficheros o directorios (rm, rmdir, unlink) bash-guard ofrece una tercera opción: moverlos a la papelera en lugar de borrarlos. Cada usuario tiene una carpeta privada dentro del directorio de la papelera. Los elementos se eliminan definitivamente de forma automática cuando superan trash.retention_days (30 por defecto) mediante una tarea programada diaria (temporizador systemd, o cron si no hay systemd)."
    ));
    out.blank();
    h_section(out, tr!("COMMANDS", "COMANDOS"));
    h_cmd(out, "trash list [--all]", tr!("List your items (root + --all: everybody's).", "Lista tus elementos (root + --all: los de todos)."));
    h_cmd(out, "trash restore <ref> [--to <path>]", tr!("Restore to the original place (or elsewhere).", "Restaura en su lugar original (u otro sitio)."));
    h_cmd(out, "trash info <ref>", tr!("Details of one item.", "Detalles de un elemento."));
    h_cmd(out, "trash delete <ref>...", tr!("Delete items permanently (asks first).", "Borra elementos definitivamente (pregunta antes)."));
    h_cmd(out, "trash empty [--all] [-y]", tr!("Empty the trash (asks first).", "Vacía la papelera (pregunta antes)."));
    h_cmd(out, "trash put <path>...", tr!("Move paths to the trash manually.", "Mueve rutas a la papelera manualmente."));
    h_cmd(out, "trash purge [--days N]", tr!("Delete expired items now (what the daily job does).", "Elimina ya los elementos caducados (lo que hace la tarea diaria)."));
    h_cmd(out, "trash setup", tr!("(root) Create the trash directory with the right permissions.", "(root) Crea el directorio de la papelera con los permisos correctos."));
    out.blank();
    h_text(out, tr!(
        "<ref> can be the list number (1 = most recent), the item ID (or a unique prefix), the original path or the file name.",
        "<ref> puede ser el número de la lista (1 = el más reciente), el ID del elemento (o un prefijo único), la ruta original o el nombre del fichero."
    ));
    out.blank();
}

fn help_config(out: &mut Out) {
    ui::banner(out, tr!("configuration", "configuración"));
    h_text(out, &trf!(
        "Everything is configured in the master file {}. It is commented, so you can edit it by hand; `bash-guard config edit` opens it in your editor and validates it before saving.",
        "Todo se configura en el fichero maestro {}. Está comentado, así que puedes editarlo a mano; `bash-guard config edit` lo abre en tu editor y lo valida antes de guardar.",
        config::path().display()
    ));
    out.blank();
    h_section(out, tr!("COMMANDS", "COMANDOS"));
    h_cmd(out, "config show", tr!("Print the file.", "Muestra el fichero."));
    h_cmd(out, "config path", tr!("Print its path.", "Muestra su ruta."));
    h_cmd(out, "config edit", tr!("Edit it safely (validation + atomic save).", "Lo edita de forma segura (validación + guardado atómico)."));
    h_cmd(out, "config get <key>", tr!("Read a value, e.g. trash.retention_days", "Lee un valor, p. ej. trash.retention_days"));
    h_cmd(out, "config set <key> <value>", tr!("Change a value (comments are preserved).", "Cambia un valor (se conservan los comentarios)."));
    h_cmd(out, "config validate", tr!("Check the file for errors.", "Comprueba si el fichero tiene errores."));
    h_cmd(out, "config reset", tr!("Restore the defaults (a backup is kept).", "Restaura los valores por defecto (se guarda copia)."));
    out.blank();
    h_section(out, tr!("MOST USED KEYS", "CLAVES MÁS USADAS"));
    for (k, d) in [
        ("general.enabled", tr!("master switch (true/false)", "interruptor general (true/false)")),
        ("general.language", tr!("\"en\" or \"es\"", "\"en\" o \"es\"")),
        ("general.min_risk", tr!("low | medium | high | critical", "low | medium | high | critical")),
        ("general.allow_bypass", tr!("allow BASH_GUARD=off", "permitir BASH_GUARD=off")),
        ("general.prompt_timeout", tr!("seconds before auto-cancel (0 = never)", "segundos antes de cancelar solo (0 = nunca)")),
        ("trash.retention_days", tr!("days in the trash (default 30)", "días en la papelera (30 por defecto)")),
        ("trash.dir", tr!("trash location", "ubicación de la papelera")),
        ("audit.syslog", tr!("log decisions to syslog", "registrar decisiones en syslog")),
    ] {
        h_cmd(out, k, d);
    }
    out.blank();
}

fn help_rules(out: &mut Out) {
    ui::banner(out, tr!("rules", "reglas"));
    h_text(out, tr!(
        "Critical commands are grouped in categories (delete, firewall, network, packages, services...). Each category has an analyzer that understands its commands and decides whether an invocation is critical (for example `apt install` is low risk but `apt purge openssh-server` is critical; `systemctl status` never asks).",
        "Los comandos críticos se agrupan en categorías (delete, firewall, network, packages, services...). Cada categoría tiene un analizador que entiende sus comandos y decide si una invocación es crítica (por ejemplo `apt install` es de riesgo bajo pero `apt purge openssh-server` es crítico; `systemctl status` nunca pregunta)."
    ));
    out.blank();
    h_section(out, tr!("COMMANDS", "COMANDOS"));
    h_cmd(out, "rules [list]", tr!("Show categories and guarded commands.", "Muestra categorías y comandos vigilados."));
    h_cmd(out, "rules add <category> <cmd>...", tr!("Guard more commands (unknown ones get a generic warning).", "Vigila más comandos (los desconocidos tienen un aviso genérico)."));
    h_cmd(out, "rules remove <cmd>...", tr!("Stop guarding commands.", "Deja de vigilar comandos."));
    h_cmd(out, "rules enable|disable <category>", tr!("Turn a whole category on/off.", "Activa/desactiva una categoría completa."));
    out.blank();
    h_text(out, tr!(
        "Custom rules with your own message and risk level can be added in the [[custom]] section of the configuration file.",
        "Se pueden añadir reglas personalizadas con tu propio mensaje y nivel de riesgo en la sección [[custom]] del fichero de configuración."
    ));
    out.blank();
}

// ---------------------------------------------------------------------------
// check / init / reload
// ---------------------------------------------------------------------------

fn cmd_check(args: Vec<String>) -> i32 {
    let mut sudo = false;
    let mut words = Vec::new();
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--sudo" => sudo = true,
            "--" => {
                words = args[i + 1..].to_vec();
                break;
            }
            _ => {
                words = args[i..].to_vec();
                break;
            }
        }
        i += 1;
    }
    guard::check(words, sudo)
}

fn cmd_init(args: Vec<String>) -> i32 {
    let l = config::load();
    i18n::set_lang(l.cfg.lang());
    match args.first().map(|s| s.as_str()).unwrap_or("bash") {
        "bash" => {
            let code = shell::init_bash(&l.cfg);
            let mut so = std::io::stdout();
            let _ = so.write_all(code.as_bytes());
            0
        }
        other => {
            eprintln!("{}", trf!("bash-guard: unsupported shell \"{}\" (only bash)", "bash-guard: shell no soportada \"{}\" (solo bash)", other));
            2
        }
    }
}

fn cmd_reload() -> i32 {
    let (_cfg, err, _) = setup();
    let mut out = Out::stdout();
    config_error_banner(&mut out, &err);
    if shell::parent_shell_protected() {
        ui::ok_line(&mut out, tr!("The list of guarded commands has been reloaded in this shell.", "Se ha recargado la lista de comandos vigilados en esta shell."));
    } else {
        ui::info_line(
            &mut out,
            tr!(
                "This shell does not have the bash-guard hook loaded. Open a new terminal or run: source /usr/share/bash-guard/bash-guard.bash",
                "Esta shell no tiene cargado el gancho de bash-guard. Abre un terminal nuevo o ejecuta: source /usr/share/bash-guard/bash-guard.bash"
            ),
        );
    }
    0
}

// ---------------------------------------------------------------------------
// status
// ---------------------------------------------------------------------------

fn kv(out: &mut Out, k: &str, v: &str) {
    out.line(format!("    {}  {}", ui::pad(&gray(k), 26), v));
}

fn timer_state() -> Option<(String, String)> {
    let active = util::probe("systemctl", &["is-active", "bash-guard-purge.timer"]).unwrap_or_else(|| "inactive".into());
    let next = util::probe("systemctl", &["show", "-p", "NextElapseUSecRealtime", "--value", "bash-guard-purge.timer"]).unwrap_or_default();
    if util::which("systemctl").is_none() {
        return None;
    }
    Some((active, next))
}

fn cmd_status() -> i32 {
    let (cfg, err, exists) = setup();
    let mut out = Out::stdout();
    ui::banner(&mut out, &format!("v{} · {}", VERSION, tr!("status", "estado")));
    config_error_banner(&mut out, &err);

    h_section(&mut out, tr!("ABOUT", "ACERCA DE"));
    kv(&mut out, tr!("Version", "Versión"), VERSION);
    kv(&mut out, tr!("Author", "Autor"), AUTHOR);
    kv(&mut out, tr!("Website", "Web"), &cyan(WEBSITE));
    out.blank();

    h_section(&mut out, tr!("PROTECTION", "PROTECCIÓN"));
    let enabled = if cfg.general.enabled {
        green(&format!("{} {}", sym(Sym::Ok), tr!("enabled", "activada")))
    } else {
        red(&format!("{} {}", sym(Sym::Err), tr!("DISABLED (general.enabled = false)", "DESACTIVADA (general.enabled = false)")))
    };
    kv(&mut out, tr!("System-wide", "En el sistema"), &enabled);
    let this_shell = if shell::parent_shell_protected() {
        green(&format!("{} {}", sym(Sym::Ok), tr!("protected", "protegida")))
    } else {
        yellow(&format!("{} {}", sym(Sym::Warn), tr!("not protected (open a new terminal)", "sin protección (abre un terminal nuevo)")))
    };
    kv(&mut out, tr!("This shell", "Esta shell"), &this_shell);
    if std::env::var("BASH_GUARD").map(|v| v == "off" || v == "0").unwrap_or(false) {
        kv(&mut out, "BASH_GUARD", &yellow(tr!("off in this session (bypass)", "off en esta sesión (bypass)")));
    }
    for (f, ok) in shell::hook_files() {
        kv(&mut out, tr!("Hook", "Gancho"), &format!("{} {}", if ok { green(sym(Sym::Ok)) } else { red(sym(Sym::Err)) }, f));
    }
    out.blank();

    h_section(&mut out, tr!("CONFIGURATION", "CONFIGURACIÓN"));
    kv(&mut out, tr!("File", "Fichero"), &format!("{}{}", config::path().display(), if exists { String::new() } else { gray(tr!(" (missing: defaults)", " (no existe: valores por defecto)")) }));
    kv(&mut out, tr!("Language", "Idioma"), &format!("{} ({})", cfg.lang().code(), if cfg.lang() == Lang::Es { "Español" } else { "English" }));
    kv(&mut out, tr!("Minimum risk", "Riesgo mínimo"), &cfg.general.min_risk);
    let (exact, globs) = cfg.watched();
    let cats = cfg.categories.values().filter(|c| c.enabled).count();
    kv(&mut out, tr!("Guarded commands", "Comandos vigilados"), &trf!("{} ({} patterns) in {} categories", "{} ({} patrones) en {} categorías", exact.len(), globs.len(), cats));
    kv(&mut out, tr!("Custom rules", "Reglas personalizadas"), &cfg.custom.len().to_string());
    kv(&mut out, tr!("Bypass", "Bypass"), &if cfg.general.allow_bypass { tr!("allowed (BASH_GUARD=off)", "permitido (BASH_GUARD=off)") } else { tr!("not allowed", "no permitido") }.to_string());
    kv(&mut out, tr!("Audit (syslog)", "Auditoría (syslog)"), if cfg.audit.syslog { "journalctl -t bash-guard" } else { "off" });
    out.blank();

    h_section(&mut out, tr!("TRASH", "PAPELERA"));
    kv(&mut out, tr!("Directory", "Directorio"), &cfg.trash.dir);
    kv(&mut out, tr!("Retention", "Retención"), &trf!("{} days", "{} días", cfg.trash.retention_days));
    let st = trash::stats(&cfg, util::is_root());
    let scope = if util::is_root() { tr!("all users", "todos los usuarios") } else { tr!("yours", "tuyos") };
    kv(&mut out, tr!("Items", "Elementos"), &format!("{} · {} ({})", st.items, util::human_size(st.bytes), scope));
    if let Some(o) = st.oldest {
        kv(&mut out, tr!("Oldest", "Más antiguo"), &util::fmt_ago(o));
    }
    if !Path::new(&cfg.trash.dir).exists() {
        kv(&mut out, "", &yellow(tr!("the directory does not exist: sudo bash-guard trash setup", "el directorio no existe: sudo bash-guard trash setup")));
    }
    match timer_state() {
        Some((active, next)) => {
            let a = if active == "active" { green(&active) } else { yellow(&active) };
            kv(&mut out, tr!("Daily cleanup", "Limpieza diaria"), &format!("systemd timer bash-guard-purge.timer: {}{}", a, if next.is_empty() || next == "n/a" { String::new() } else { gray(&format!(" · {} {}", tr!("next", "próxima"), next)) }));
        }
        None => {
            let cron = Path::new("/etc/cron.daily/bash-guard").exists();
            kv(&mut out, tr!("Daily cleanup", "Limpieza diaria"), &if cron { green("/etc/cron.daily/bash-guard") } else { yellow(tr!("not found", "no encontrada")) });
        }
    }
    out.blank();
    0
}

// ---------------------------------------------------------------------------
// explain
// ---------------------------------------------------------------------------

fn cmd_explain(args: Vec<String>) -> i32 {
    let (cfg, err, _) = setup();
    let mut out = Out::stdout();
    config_error_banner(&mut out, &err);
    if args.is_empty() {
        ui::err_line(&mut out, tr!("Usage: bash-guard explain \"<command line>\"", "Uso: bash-guard explain \"<línea de comando>\""));
        return 2;
    }
    let line = args.join(" ");
    let mut words = if args.len() == 1 { shell_split(&args[0]) } else { args.clone() };
    // Expand globs like the shell would.
    let mut expanded = Vec::new();
    for (i, w) in words.drain(..).enumerate() {
        if i > 0 && util::has_glob_chars(&w) {
            let m = util::expand_glob(&w);
            if m.is_empty() {
                expanded.push(w);
            } else {
                expanded.extend(m);
            }
        } else {
            expanded.push(w);
        }
    }
    let words = expanded;
    if words.is_empty() {
        return 2;
    }
    let (sudo, name_word, rest) = if words[0] == "sudo" {
        let s = guard::parse_sudo(&words[1..]);
        if s.command.is_empty() {
            render::not_critical(&mut out, &line, None);
            return 0;
        }
        (true, s.command[0].clone(), s.command[1..].to_vec())
    } else {
        (false, words[0].clone(), words[1..].to_vec())
    };
    let name = Path::new(&name_word).file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or(name_word.clone());
    let ctx = Ctx::new(&cfg, &name, rest, sudo, sudo || util::is_root());
    match analysis::analyze(&ctx) {
        Some(a) => {
            let c = render::card(&a, &line, &cfg, out.width, &Mode::Explain);
            render::render(&mut out, &c);
            out.blank();
        }
        None => {
            render::not_critical(&mut out, &line, cfg.category_of(&name));
        }
    }
    0
}

// ---------------------------------------------------------------------------
// rules
// ---------------------------------------------------------------------------

fn cmd_rules(args: Vec<String>) -> i32 {
    let (cfg, err, _) = setup();
    let mut out = Out::stdout();
    config_error_banner(&mut out, &err);
    let sub = args.first().map(|s| s.as_str()).unwrap_or("list");
    match sub {
        "list" | "ls" => {
            ui::banner(&mut out, tr!("guarded commands", "comandos vigilados"));
            for (key, cat) in &cfg.categories {
                let state = if cat.enabled { green(sym(Sym::Ok)) } else { red(sym(Sym::Err)) };
                out.line(format!(
                    "  {} {} {}",
                    state,
                    bold(&ui::pad(&category_label(key), 30)),
                    gray(&format!("[{}]{}", key, if cat.enabled { "" } else { tr!(" disabled", " desactivada") }))
                ));
                let list = cat.commands.join("  ");
                for l in ui::wrap(&list, out.width.saturating_sub(8)) {
                    out.line(format!("      {}", if cat.enabled { cyan(&l) } else { dim(&l) }));
                }
            }
            if !cfg.custom.is_empty() {
                out.blank();
                out.line(format!("  {} {}", magenta(sym(Sym::Tip)), bold(tr!("Custom rules", "Reglas personalizadas"))));
                for r in &cfg.custom {
                    let subs = if r.subcommands.is_empty() { "*".to_string() } else { r.subcommands.join(" | ") };
                    out.line(format!("      {} {}  {}", cyan(&r.command), gray(&subs), gray(&format!("[{}]", Risk::parse(&r.risk).unwrap_or(Risk::High).key()))));
                }
            }
            out.blank();
            out.line(format!("  {}", gray(&trf!("Minimum risk that asks: {}  ·  Edit: sudo bash-guard rules add|remove|enable|disable", "Riesgo mínimo que pregunta: {}  ·  Editar: sudo bash-guard rules add|remove|enable|disable", cfg.general.min_risk))));
            out.blank();
            0
        }
        "add" => {
            if args.len() < 3 {
                ui::err_line(&mut out, tr!("Usage: bash-guard rules add <category> <command>...", "Uso: bash-guard rules add <categoría> <comando>..."));
                return 2;
            }
            rules_edit(&mut out, |doc| {
                let cat = &args[1];
                let cmds = &args[2..];
                for c in cmds {
                    if !config::valid_command_name(c) {
                        return Err(trf!("invalid command name \"{}\"", "nombre de comando no válido \"{}\"", c));
                    }
                }
                let cats = doc.entry("categories").or_insert(toml_edit::Item::Table(toml_edit::Table::new()));
                let cats = cats.as_table_mut().ok_or("categories")?;
                cats.set_implicit(true);
                if !cats.contains_key(cat) {
                    let mut t = toml_edit::Table::new();
                    t.insert("enabled", toml_edit::value(true));
                    t.insert("commands", toml_edit::value(toml_edit::Array::new()));
                    cats.insert(cat, toml_edit::Item::Table(t));
                }
                let arr = cats[cat.as_str()]["commands"].as_array_mut().ok_or("commands")?;
                for c in cmds {
                    if !arr.iter().any(|v| v.as_str() == Some(c)) {
                        arr.push(c.as_str());
                    }
                }
                Ok(trf!("Added to [{}]: {}", "Añadido a [{}]: {}", cat, cmds.join(", ")))
            })
        }
        "remove" | "rm" | "del" => {
            if args.len() < 2 {
                ui::err_line(&mut out, tr!("Usage: bash-guard rules remove <command>...", "Uso: bash-guard rules remove <comando>..."));
                return 2;
            }
            rules_edit(&mut out, |doc| {
                let cmds = &args[1..];
                let mut removed = Vec::new();
                if let Some(cats) = doc.get_mut("categories").and_then(|c| c.as_table_mut()) {
                    for (_k, v) in cats.iter_mut() {
                        if let Some(arr) = v.get_mut("commands").and_then(|c| c.as_array_mut()) {
                            let before = arr.len();
                            arr.retain(|x| !cmds.iter().any(|c| x.as_str() == Some(c)));
                            if arr.len() != before {
                                removed.push(());
                            }
                        }
                    }
                }
                if removed.is_empty() {
                    Err(trf!("{} was not in any category", "{} no estaba en ninguna categoría", cmds.join(", ")))
                } else {
                    Ok(trf!("No longer guarded: {}", "Ya no se vigila: {}", cmds.join(", ")))
                }
            })
        }
        "enable" | "disable" => {
            let Some(cat) = args.get(1).cloned() else {
                ui::err_line(&mut out, tr!("Usage: bash-guard rules enable|disable <category>", "Uso: bash-guard rules enable|disable <categoría>"));
                return 2;
            };
            let on = sub == "enable";
            rules_edit(&mut out, move |doc| {
                let t = doc
                    .get_mut("categories")
                    .and_then(|c| c.get_mut(&cat))
                    .and_then(|c| c.as_table_mut())
                    .ok_or_else(|| trf!("unknown category \"{}\"", "categoría desconocida \"{}\"", cat))?;
                t.insert("enabled", toml_edit::value(on));
                Ok(if on { trf!("Category [{}] enabled", "Categoría [{}] activada", cat) } else { trf!("Category [{}] disabled", "Categoría [{}] desactivada", cat) })
            })
        }
        other => {
            ui::err_line(&mut out, &trf!("Unknown subcommand \"{}\". See `bash-guard help rules`.", "Subcomando desconocido \"{}\". Ver `bash-guard help rules`.", other));
            2
        }
    }
}

fn rules_edit<F>(out: &mut Out, f: F) -> i32
where
    F: FnOnce(&mut toml_edit::DocumentMut) -> Result<String, String>,
{
    let mut doc = match config::read_document() {
        Ok(d) => d,
        Err(e) => {
            ui::err_line(out, &e);
            return 1;
        }
    };
    let msg = match f(&mut doc) {
        Ok(m) => m,
        Err(e) => {
            ui::err_line(out, &e);
            return 1;
        }
    };
    match config::write_document(&doc) {
        Ok(()) => {
            ui::ok_line(out, &msg);
            ui::info_line(out, &shell::reload_hint());
            0
        }
        Err(e) => {
            ui::err_line(out, &e);
            1
        }
    }
}

// ---------------------------------------------------------------------------
// trash
// ---------------------------------------------------------------------------

/// Simple yes/no question on the terminal (default No).
fn ask_yes_no(question: &str) -> bool {
    let Ok((mut out, mut input)) = Out::tty() else { return false };
    let (y, n, _) = render::keys();
    out.raw(format!("  {} {} [{}/{}]: ", yellow(sym(Sym::Warn)), bold(question), green(y), red(&n.to_uppercase())));
    matches!(input.read_line().map(|s| s.to_lowercase()).as_deref(), Some("y") | Some("yes") | Some("s") | Some("si") | Some("sí"))
}

fn cmd_trash(args: Vec<String>) -> i32 {
    let (cfg, err, _) = setup();
    let mut out = Out::stdout();
    config_error_banner(&mut out, &err);
    let sub = args.first().map(|s| s.as_str()).unwrap_or("list");
    let rest: Vec<String> = args.iter().skip(1).cloned().collect();
    let all = rest.iter().any(|a| a == "--all" || a == "-a");
    let yes = rest.iter().any(|a| a == "-y" || a == "--yes");
    let pos: Vec<String> = rest.iter().filter(|a| !a.starts_with('-')).cloned().collect();
    match sub {
        "list" | "ls" => {
            let items = trash::list(&cfg, all);
            ui::banner(&mut out, tr!("recycle bin", "papelera de reciclaje"));
            if items.is_empty() {
                ui::ok_line(&mut out, tr!("The trash is empty.", "La papelera está vacía."));
                out.blank();
                return 0;
            }
            let now = util::now_secs();
            let days = cfg.trash.retention_days;
            let mut headers = vec!["#", "ID", tr!("DELETED", "BORRADO"), tr!("EXPIRES", "CADUCA"), tr!("SIZE", "TAMAÑO")];
            if all {
                headers.push(tr!("USER", "USUARIO"));
            }
            headers.push(tr!("ORIGINAL PATH", "RUTA ORIGINAL"));
            let rows: Vec<Vec<String>> = items
                .iter()
                .enumerate()
                .map(|(i, it)| {
                    let left = it.expires_at(days) - now;
                    let exp = if left <= 0 {
                        red(tr!("next purge", "próxima purga"))
                    } else if left < 3 * 86400 {
                        yellow(&trf!("in {}", "en {}", util::fmt_duration(left)))
                    } else {
                        gray(&trf!("in {}", "en {}", util::fmt_duration(left)))
                    };
                    let path = format!("{}{}", util::display_path(Path::new(&it.original_path)), if it.kind == "dir" { "/" } else { "" });
                    let mut r = vec![
                        bold(&(i + 1).to_string()),
                        cyan(&it.id),
                        util::fmt_time(it.deleted_at),
                        exp,
                        util::human_size(it.size),
                    ];
                    if all {
                        r.push(it.user.clone());
                    }
                    r.push(path);
                    r
                })
                .collect();
            ui::table(&mut out, &headers, &rows, 2);
            out.blank();
            let total: u64 = items.iter().map(|i| i.size).sum();
            out.line(format!(
                "  {}",
                gray(&trf!(
                    "{} items · {} · kept {} days · restore: bash-guard trash restore <#|ID>",
                    "{} elementos · {} · se conservan {} días · restaurar: bash-guard trash restore <#|ID>",
                    items.len(),
                    util::human_size(total),
                    days
                ))
            ));
            out.blank();
            0
        }
        "restore" | "undo" | "recover" => {
            if pos.is_empty() {
                ui::err_line(&mut out, tr!("Usage: bash-guard trash restore <#|ID|path> [--to <path>]", "Uso: bash-guard trash restore <#|ID|ruta> [--to <ruta>]"));
                return 2;
            }
            let to = rest.iter().position(|a| a == "--to").and_then(|i| rest.get(i + 1)).cloned();
            let keys: Vec<&String> = pos.iter().filter(|p| Some(*p) != to.as_ref()).collect();
            // Resolve all references first (list numbers shift after each restore).
            let mut resolved = Vec::new();
            for k in &keys {
                match trash::find(&cfg, k, all || util::is_root()) {
                    Ok(it) => resolved.push(it),
                    Err(e) => {
                        ui::err_line(&mut out, &e);
                        return 1;
                    }
                }
            }
            let mut code = 0;
            for it in resolved {
                match trash::restore(&it, to.as_deref()) {
                    Ok(p) => ui::ok_line(&mut out, &trf!("Restored: {}", "Restaurado: {}", p.display())),
                    Err(e) => {
                        ui::err_line(&mut out, &e);
                        code = 1;
                    }
                }
            }
            code
        }
        "info" | "show" => {
            let Some(k) = pos.first() else {
                ui::err_line(&mut out, tr!("Usage: bash-guard trash info <#|ID>", "Uso: bash-guard trash info <#|ID>"));
                return 2;
            };
            match trash::find(&cfg, k, all || util::is_root()) {
                Ok(it) => {
                    ui::banner(&mut out, tr!("trash item", "elemento de la papelera"));
                    kv(&mut out, "ID", &cyan(&it.id));
                    kv(&mut out, tr!("Original path", "Ruta original"), &it.original_path);
                    kv(&mut out, tr!("Type", "Tipo"), &trash::kind_label(&it.kind));
                    kv(&mut out, tr!("Size", "Tamaño"), &util::human_size(it.size));
                    kv(&mut out, tr!("Deleted", "Borrado"), &format!("{} ({})", util::fmt_time(it.deleted_at), util::fmt_ago(it.deleted_at)));
                    kv(&mut out, tr!("Expires", "Caduca"), &util::fmt_time(it.expires_at(cfg.trash.retention_days)));
                    kv(&mut out, tr!("User", "Usuario"), &it.user);
                    if !it.command.is_empty() {
                        kv(&mut out, tr!("Command", "Comando"), &it.command);
                    }
                    kv(&mut out, tr!("Stored at", "Guardado en"), &gray(&it.data_path().display().to_string()));
                    out.blank();
                    0
                }
                Err(e) => {
                    ui::err_line(&mut out, &e);
                    1
                }
            }
        }
        "delete" | "rm" => {
            if pos.is_empty() {
                ui::err_line(&mut out, tr!("Usage: bash-guard trash delete <#|ID>...", "Uso: bash-guard trash delete <#|ID>..."));
                return 2;
            }
            let mut items = Vec::new();
            for k in &pos {
                match trash::find(&cfg, k, all || util::is_root()) {
                    Ok(it) => items.push(it),
                    Err(e) => {
                        ui::err_line(&mut out, &e);
                        return 1;
                    }
                }
            }
            for it in &items {
                out.line(format!("    {} {} {}", red(sym(Sym::Bullet)), it.original_path, gray(&format!("({})", util::human_size(it.size)))));
            }
            if !yes && !ask_yes_no(&trf!("Delete these {} items PERMANENTLY?", "¿Borrar DEFINITIVAMENTE estos {} elementos?", items.len())) {
                ui::info_line(&mut out, tr!("Cancelled.", "Cancelado."));
                return 1;
            }
            let mut code = 0;
            for it in &items {
                match trash::delete(it) {
                    Ok(()) => ui::ok_line(&mut out, &trf!("Deleted permanently: {}", "Borrado definitivamente: {}", it.original_path)),
                    Err(e) => {
                        ui::err_line(&mut out, &e);
                        code = 1;
                    }
                }
            }
            code
        }
        "empty" => {
            let st = trash::stats(&cfg, all && util::is_root());
            if st.items == 0 {
                ui::ok_line(&mut out, tr!("The trash is already empty.", "La papelera ya está vacía."));
                return 0;
            }
            let q = trf!(
                "Empty the trash{}? {} items ({}) will be deleted PERMANENTLY",
                "¿Vaciar la papelera{}? Se borrarán DEFINITIVAMENTE {} elementos ({})",
                if all { tr!(" of ALL users", " de TODOS los usuarios") } else { "" },
                st.items,
                util::human_size(st.bytes)
            );
            if !yes && !ask_yes_no(&q) {
                ui::info_line(&mut out, tr!("Cancelled.", "Cancelado."));
                return 1;
            }
            let rep = trash::purge(&cfg, 0, all && util::is_root());
            for e in &rep.errors {
                ui::err_line(&mut out, e);
            }
            ui::ok_line(&mut out, &trf!("{} items deleted ({}).", "{} elementos borrados ({}).", rep.removed, util::human_size(rep.bytes)));
            if rep.errors.is_empty() {
                0
            } else {
                1
            }
        }
        "purge" => {
            let days = rest.iter().position(|a| a == "--days").and_then(|i| rest.get(i + 1)).and_then(|d| d.parse().ok()).unwrap_or(cfg.trash.retention_days);
            let quiet = rest.iter().any(|a| a == "--quiet" || a == "-q");
            let everyone = util::is_root();
            let rep = trash::purge(&cfg, days, everyone);
            let msg = trf!(
                "purge: {} items older than {} days deleted ({})",
                "purga: {} elementos de más de {} días eliminados ({})",
                rep.removed,
                days,
                util::human_size(rep.bytes)
            );
            if rep.removed > 0 || !rep.errors.is_empty() {
                crate::audit::send(&msg);
            }
            if !quiet {
                ui::ok_line(&mut out, &msg);
            }
            for e in &rep.errors {
                ui::err_line(&mut out, e);
            }
            if rep.errors.is_empty() {
                0
            } else {
                1
            }
        }
        "put" | "add" => {
            let origin = rest.iter().position(|a| a == "--origin").and_then(|i| rest.get(i + 1)).cloned().unwrap_or_else(|| "bash-guard trash put".into());
            let mut paths = Vec::new();
            let mut skip = false;
            let mut after_dd = false;
            for a in &rest {
                if skip {
                    skip = false;
                    continue;
                }
                if !after_dd {
                    if a == "--origin" {
                        skip = true;
                        continue;
                    }
                    if a == "--" {
                        after_dd = true;
                        continue;
                    }
                    if a.starts_with('-') {
                        continue;
                    }
                }
                paths.push(std::path::PathBuf::from(a));
            }
            if paths.is_empty() {
                ui::err_line(&mut out, tr!("Usage: bash-guard trash put <path>...", "Uso: bash-guard trash put <ruta>..."));
                return 2;
            }
            if guard::trash_targets(&cfg, &mut out, &paths, &origin, None) {
                0
            } else {
                1
            }
        }
        "setup" => match trash::setup(&cfg) {
            Ok(p) => {
                ui::ok_line(&mut out, &trf!("Trash directory ready: {} (mode 1777, one private folder per user)", "Directorio de la papelera listo: {} (modo 1777, una carpeta privada por usuario)", p.display()));
                0
            }
            Err(e) => {
                ui::err_line(&mut out, &trf!("{} (run it with sudo)", "{} (ejecútalo con sudo)", e));
                1
            }
        },
        "path" | "dir" => {
            println!("{}", trash::base_dir(&cfg).join(util::euid().to_string()).display());
            0
        }
        other => {
            ui::err_line(&mut out, &trf!("Unknown subcommand \"{}\". See `bash-guard help trash`.", "Subcomando desconocido \"{}\". Ver `bash-guard help trash`.", other));
            2
        }
    }
}

// ---------------------------------------------------------------------------
// config / lang / enable / disable
// ---------------------------------------------------------------------------

fn item_to_string(item: &toml_edit::Item) -> String {
    match item {
        toml_edit::Item::Value(v) => match v {
            toml_edit::Value::String(s) => s.value().to_string(),
            other => other.to_string().trim().to_string(),
        },
        toml_edit::Item::Table(t) => t.to_string(),
        other => other.to_string(),
    }
}

fn cmd_config(args: Vec<String>) -> i32 {
    let (_cfg, _err, _) = setup();
    let mut out = Out::stdout();
    let sub = args.first().map(|s| s.as_str()).unwrap_or("show");
    match sub {
        "show" | "cat" => match std::fs::read_to_string(config::path()) {
            Ok(t) => {
                print!("{}", t);
                0
            }
            Err(_) => {
                print!("{}", config::TEMPLATE);
                0
            }
        },
        "path" => {
            println!("{}", config::path().display());
            0
        }
        "validate" | "check" => {
            let p = config::path();
            match std::fs::read_to_string(&p) {
                Ok(t) => match config::parse(&t) {
                    Ok(_) => {
                        ui::ok_line(&mut out, &trf!("{} is valid.", "{} es válido.", p.display()));
                        0
                    }
                    Err(e) => {
                        ui::err_line(&mut out, &trf!("{} has errors:", "{} tiene errores:", p.display()));
                        for l in e.lines() {
                            out.line(format!("      {}", yellow(l)));
                        }
                        1
                    }
                },
                Err(e) => {
                    ui::err_line(&mut out, &format!("{}: {}", p.display(), e));
                    1
                }
            }
        }
        "get" => {
            let Some(key) = args.get(1) else {
                ui::err_line(&mut out, tr!("Usage: bash-guard config get <key>", "Uso: bash-guard config get <clave>"));
                return 2;
            };
            let doc = match config::read_document() {
                Ok(d) => d,
                Err(e) => {
                    ui::err_line(&mut out, &e);
                    return 1;
                }
            };
            match config::get_item(&doc, key) {
                Some(i) => {
                    println!("{}", item_to_string(i));
                    0
                }
                None => {
                    ui::err_line(&mut out, &trf!("unknown key \"{}\"", "clave desconocida \"{}\"", key));
                    1
                }
            }
        }
        "set" => {
            if args.len() < 3 {
                ui::err_line(&mut out, tr!("Usage: bash-guard config set <key> <value>", "Uso: bash-guard config set <clave> <valor>"));
                return 2;
            }
            let key = args[1].clone();
            let value = args[2..].join(" ");
            let mut doc = match config::read_document() {
                Ok(d) => d,
                Err(e) => {
                    ui::err_line(&mut out, &e);
                    return 1;
                }
            };
            if let Err(e) = config::set_value(&mut doc, &key, &value) {
                ui::err_line(&mut out, &e);
                return 1;
            }
            match config::write_document(&doc) {
                Ok(()) => {
                    // Show messages in the new language if it changed.
                    if key == "general.language" {
                        if let Some(l) = Lang::parse(&value) {
                            i18n::set_lang(l);
                        }
                    }
                    ui::ok_line(&mut out, &format!("{} = {}", bold(&key), cyan(&value)));
                    if key.starts_with("categories") || key == "general.enabled" {
                        ui::info_line(&mut out, &shell::reload_hint());
                    }
                    0
                }
                Err(e) => {
                    ui::err_line(&mut out, &e);
                    1
                }
            }
        }
        "edit" => config_edit(&mut out),
        "reset" => {
            if !ask_yes_no(tr!("Replace the configuration with the defaults? (a .bak copy is kept)", "¿Sustituir la configuración por los valores por defecto? (se guarda una copia .bak)")) {
                ui::info_line(&mut out, tr!("Cancelled.", "Cancelado."));
                return 1;
            }
            let p = config::path();
            if p.exists() {
                let bak = p.with_extension(format!("toml.{}.bak", util::stamp_for_name(util::now_secs())));
                if let Err(e) = std::fs::copy(&p, &bak) {
                    ui::err_line(&mut out, &e.to_string());
                    return 1;
                }
                ui::info_line(&mut out, &trf!("Backup: {}", "Copia: {}", bak.display()));
            }
            match config::write_text(&config::template_with_lang(i18n::current())) {
                Ok(()) => {
                    ui::ok_line(&mut out, tr!("Configuration restored to the defaults.", "Configuración restaurada a los valores por defecto."));
                    0
                }
                Err(e) => {
                    ui::err_line(&mut out, &e);
                    1
                }
            }
        }
        other => {
            ui::err_line(&mut out, &trf!("Unknown subcommand \"{}\". See `bash-guard help config`.", "Subcomando desconocido \"{}\". Ver `bash-guard help config`.", other));
            2
        }
    }
}

fn config_edit(out: &mut Out) -> i32 {
    let p = config::path();
    let original = std::fs::read_to_string(&p).unwrap_or_else(|_| config::TEMPLATE.to_string());
    if !util::is_root() && !util::access_ok(&p, libc::W_OK) {
        ui::err_line(out, &trf!("You cannot write {} (use: sudo bash-guard config edit)", "No puedes escribir {} (usa: sudo bash-guard config edit)", p.display()));
        return 1;
    }
    let tmp = std::env::temp_dir().join(format!("bash-guard-config-{}.toml", std::process::id()));
    if std::fs::write(&tmp, &original).is_err() {
        ui::err_line(out, tr!("Cannot create a temporary file.", "No se puede crear un fichero temporal."));
        return 1;
    }
    let editor = std::env::var("VISUAL")
        .or_else(|_| std::env::var("EDITOR"))
        .ok()
        .filter(|e| !e.trim().is_empty())
        .unwrap_or_else(|| if util::which("sensible-editor").is_some() { "sensible-editor".into() } else if util::which("nano").is_some() { "nano".into() } else { "vi".into() });
    loop {
        let status = Command::new("sh").arg("-c").arg(format!("{} \"$1\"", editor)).arg("sh").arg(&tmp).status();
        if status.is_err() {
            ui::err_line(out, &trf!("Cannot run the editor \"{}\"", "No se puede ejecutar el editor \"{}\"", editor));
            let _ = std::fs::remove_file(&tmp);
            return 1;
        }
        let text = std::fs::read_to_string(&tmp).unwrap_or_default();
        if text == original {
            ui::info_line(out, tr!("No changes.", "Sin cambios."));
            let _ = std::fs::remove_file(&tmp);
            return 0;
        }
        match config::parse(&text) {
            Ok(_) => match config::write_text(&text) {
                Ok(()) => {
                    let _ = std::fs::remove_file(&tmp);
                    ui::ok_line(out, &trf!("Saved {}", "Guardado {}", p.display()));
                    ui::info_line(out, &shell::reload_hint());
                    return 0;
                }
                Err(e) => {
                    ui::err_line(out, &e);
                    let _ = std::fs::remove_file(&tmp);
                    return 1;
                }
            },
            Err(e) => {
                ui::err_line(out, tr!("The file has errors:", "El fichero tiene errores:"));
                for l in e.lines() {
                    out.line(format!("      {}", yellow(l)));
                }
                if !ask_yes_no(tr!("Edit again? (No = discard the changes)", "¿Editar de nuevo? (No = descartar los cambios)")) {
                    let _ = std::fs::remove_file(&tmp);
                    ui::info_line(out, tr!("Changes discarded; the configuration was not modified.", "Cambios descartados; la configuración no se ha modificado."));
                    return 1;
                }
            }
        }
    }
}

fn cmd_lang(args: Vec<String>) -> i32 {
    let (cfg, _err, _) = setup();
    let mut out = Out::stdout();
    let Some(v) = args.first() else {
        out.line(format!(
            "  {} {}: {}",
            cyan(sym(Sym::Info)),
            tr!("Language", "Idioma"),
            bold(if cfg.lang() == Lang::Es { "es (Español)" } else { "en (English)" })
        ));
        out.line(format!("  {}", gray(tr!("Change it with: sudo bash-guard lang en|es", "Cámbialo con: sudo bash-guard lang en|es"))));
        return 0;
    };
    let Some(lang) = Lang::parse(v) else {
        ui::err_line(&mut out, &trf!("Unknown language \"{}\" (use en or es)", "Idioma desconocido \"{}\" (usa en o es)", v));
        return 2;
    };
    let mut doc = match config::read_document() {
        Ok(d) => d,
        Err(e) => {
            ui::err_line(&mut out, &e);
            return 1;
        }
    };
    if let Err(e) = config::set_value(&mut doc, "general.language", lang.code()) {
        ui::err_line(&mut out, &e);
        return 1;
    }
    match config::write_document(&doc) {
        Ok(()) => {
            i18n::set_lang(lang);
            ui::ok_line(&mut out, tr!("Language set to English.", "Idioma cambiado a español."));
            0
        }
        Err(e) => {
            ui::err_line(&mut out, &e);
            1
        }
    }
}

fn cmd_enable(on: bool) -> i32 {
    let (_cfg, _err, _) = setup();
    let mut out = Out::stdout();
    let mut doc = match config::read_document() {
        Ok(d) => d,
        Err(e) => {
            ui::err_line(&mut out, &e);
            return 1;
        }
    };
    let _ = config::set_value(&mut doc, "general.enabled", if on { "true" } else { "false" });
    match config::write_document(&doc) {
        Ok(()) => {
            if on {
                ui::ok_line(&mut out, tr!("bash-guard ENABLED for the whole system.", "bash-guard ACTIVADO en todo el sistema."));
            } else {
                ui::warn_line(&mut out, tr!("bash-guard DISABLED for the whole system: critical commands will run without confirmation.", "bash-guard DESACTIVADO en todo el sistema: los comandos críticos se ejecutarán sin confirmación."));
            }
            ui::info_line(&mut out, &shell::reload_hint());
            0
        }
        Err(e) => {
            ui::err_line(&mut out, &e);
            1
        }
    }
}

fn cmd_disable(args: Vec<String>) -> i32 {
    let yes = args.iter().any(|a| a == "-y" || a == "--yes");
    setup();
    if !yes && !ask_yes_no(tr!("Disable the protection for EVERY user of this system?", "¿Desactivar la protección para TODOS los usuarios del sistema?")) {
        let mut out = Out::stdout();
        ui::info_line(&mut out, tr!("Cancelled.", "Cancelado."));
        return 1;
    }
    cmd_enable(false)
}

// ---------------------------------------------------------------------------
// Dynamic completion helper (used by the bash completion script)
// ---------------------------------------------------------------------------

fn cmd_complete(args: Vec<String>) -> i32 {
    let l = config::load();
    let what = args.first().map(|s| s.as_str()).unwrap_or("");
    match what {
        "categories" => {
            for k in l.cfg.categories.keys() {
                println!("{}", k);
            }
        }
        "guarded" => {
            let (exact, globs) = l.cfg.watched();
            for c in exact.iter().chain(globs.iter()) {
                println!("{}", c);
            }
        }
        "trash" => {
            for (i, it) in trash::list(&l.cfg, false).iter().enumerate() {
                println!("{}", i + 1);
                println!("{}", it.id);
            }
        }
        "keys" => {
            if let Ok(doc) = config::TEMPLATE.parse::<toml_edit::DocumentMut>() {
                for sec in ["general", "trash", "audit", "rules"] {
                    if let Some(t) = doc.get(sec).and_then(|t| t.as_table()) {
                        for (k, _) in t.iter() {
                            println!("{}.{}", sec, k);
                        }
                    }
                }
            }
        }
        _ => {}
    }
    0
}
