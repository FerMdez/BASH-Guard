//! `bash-guard check`: the interception flow used by the Bash hook.
//!
//! Exit codes (understood by the shell hook):
//! * 0 → run the command
//! * 1 → cancelled by the user (or no terminal to ask)
//! * 2 → handled: items moved to the trash, do not run the command
//! * 3 → trash requested but it failed (do not run the command)
//! * anything else → internal error (the hook does not run the command)

use std::os::unix::io::AsRawFd;
use std::path::PathBuf;
use std::process::Command;

use crate::analysis::{self, join_cmd, Analysis, Ctx};
use crate::config::{self, Config};
use crate::render::{self, Decision, Mode};
use crate::ui::{self, bold, gray, magenta, red, sym, yellow, Out, Sym};
use crate::util;
use crate::{audit, i18n, trash};
use crate::{tr, trf};

pub const RUN: i32 = 0;
pub const CANCELLED: i32 = 1;
pub const HANDLED: i32 = 2;
pub const TRASH_FAILED: i32 = 3;

/// Bash builtins that may be guarded (they never exist in PATH as such).
const BUILTINS: &[&str] = &["kill"];

/// Result of parsing a `sudo ...` command line.
#[derive(Debug, Default, Clone)]
pub struct SudoCmd {
    pub target_user: Option<String>,
    pub edit: bool,
    pub command: Vec<String>,
    pub info_only: bool,
}

/// Splits sudo options from the command it runs.
pub fn parse_sudo(args: &[String]) -> SudoCmd {
    let mut s = SudoCmd::default();
    let with_value_short = "ugpCDrtTUhR";
    let with_value_long = [
        "user", "group", "prompt", "close-from", "chdir", "role", "type", "other-user", "host", "chroot", "command-timeout",
    ];
    let mut i = 0;
    while i < args.len() {
        let a = &args[i];
        if a == "--" {
            i += 1;
            break;
        }
        if let Some(long) = a.strip_prefix("--") {
            let (k, v) = match long.split_once('=') {
                Some((k, v)) => (k, Some(v.to_string())),
                None => (long, None),
            };
            match k {
                "edit" => s.edit = true,
                "list" | "validate" | "version" | "help" | "remove-timestamp" | "reset-timestamp" => s.info_only = true,
                _ => {}
            }
            if with_value_long.contains(&k) {
                let val = match v {
                    Some(v) => v,
                    None => {
                        i += 1;
                        args.get(i).cloned().unwrap_or_default()
                    }
                };
                if k == "user" {
                    s.target_user = Some(val);
                }
            }
            i += 1;
            continue;
        }
        if a.starts_with('-') && a.len() > 1 {
            let chars: Vec<char> = a[1..].chars().collect();
            let mut j = 0;
            while j < chars.len() {
                let c = chars[j];
                match c {
                    'e' => s.edit = true,
                    'l' | 'v' | 'V' | 'k' | 'K' => s.info_only = true,
                    _ => {}
                }
                if with_value_short.contains(c) {
                    // `-h` alone is help; `-h host` takes a value only in newer sudo.
                    if c == 'h' && j + 1 == chars.len() && args.get(i + 1).map(|n| n.starts_with('-')).unwrap_or(true) {
                        s.info_only = true;
                        break;
                    }
                    let rest: String = chars[j + 1..].iter().collect();
                    let val = if !rest.is_empty() {
                        rest
                    } else {
                        i += 1;
                        args.get(i).cloned().unwrap_or_default()
                    };
                    if c == 'u' {
                        s.target_user = Some(val);
                    }
                    break;
                }
                j += 1;
            }
            i += 1;
            continue;
        }
        // Environment assignments (sudo VAR=value cmd).
        if a.contains('=') && !a.starts_with('=') && a.split('=').next().map(|k| k.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')).unwrap_or(false) {
            i += 1;
            continue;
        }
        break;
    }
    s.command = args[i.min(args.len())..].to_vec();
    s
}

fn target_is_root(user: &Option<String>) -> bool {
    match user {
        None => true,
        Some(u) => {
            let u = u.trim_start_matches('#');
            u == "root" || u == "0" || util::user_by_name(u).map(|x| x.uid == 0).unwrap_or(false)
        }
    }
}

fn bypass_requested() -> bool {
    matches!(
        std::env::var("BASH_GUARD").map(|v| v.to_lowercase()).as_deref(),
        Ok("off") | Ok("0") | Ok("false") | Ok("no") | Ok("disable") | Ok("disabled")
    )
}

/// Entry point of `bash-guard check [--sudo] -- <words...>`.
pub fn check(words: Vec<String>, via_sudo: bool) -> i32 {
    let loaded = config::load();
    let cfg = loaded.cfg;
    i18n::set_lang(cfg.lang());
    ui::configure(&cfg.general.color, cfg.general.unicode, ui::is_tty(2));

    if let Some(err) = &loaded.error {
        let mut e = Out::stderr();
        e.line(format!(
            "{} {}",
            yellow(sym(Sym::Warn)),
            trf!(
                "bash-guard: the configuration file has errors, using the defaults ({})",
                "bash-guard: el fichero de configuración tiene errores, se usan los valores por defecto ({})",
                err.lines().next().unwrap_or("")
            )
        ));
    }
    if !cfg.general.enabled || words.is_empty() {
        return RUN;
    }

    // Work out the real command.
    let (name_word, args, as_root, sudo_root) = if via_sudo {
        let s = parse_sudo(&words);
        if s.info_only || (s.command.is_empty() && !s.edit) {
            return RUN;
        }
        let root = target_is_root(&s.target_user);
        if s.edit {
            ("sudoedit".to_string(), s.command.clone(), root, root)
        } else {
            (s.command[0].clone(), s.command[1..].to_vec(), root, root)
        }
    } else {
        (words[0].clone(), words[1..].to_vec(), util::is_root(), false)
    };
    let name = std::path::Path::new(&name_word)
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or(name_word.clone());
    // sudoedit / sudo -e edits files like an editor.
    let name = if name == "sudoedit" { "nano".to_string() } else { name };
    if !BUILTINS.contains(&name.as_str()) && util::which(&name_word).is_none() && util::which(&name).is_none() {
        return RUN; // "command not found" will be reported by Bash itself
    }

    let cmdline = if via_sudo { format!("sudo {}", join_cmd(&words[0], &words[1..])) } else { join_cmd(&name_word, &args) };

    let ctx = Ctx::new(&cfg, &name, args.clone(), via_sudo, as_root);
    // A bug in an analyzer must never leave the administrator without a
    // decision: fall back to the generic warning.
    let prev_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(|_| {}));
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| analysis::analyze(&ctx)));
    std::panic::set_hook(prev_hook);
    let analysis = match result {
        Ok(Some(a)) => a,
        Ok(None) => return RUN,
        Err(_) => {
            let cat = cfg.category_of(&name).unwrap_or("custom").to_string();
            let mut a = crate::analysis::misc::generic(&ctx, &cat);
            a.warn(tr!(
                "bash-guard hit an internal error while analysing this command; only a generic warning is available.",
                "bash-guard sufrió un error interno al analizar este comando; solo hay disponible un aviso genérico."
            ));
            a
        }
    };

    if cfg.general.allow_bypass && bypass_requested() {
        audit::log(&cfg, "bypass", analysis.risk.key(), &analysis.category, &cmdline);
        return RUN;
    }

    let trash_allowed = analysis.trash.is_some() && cfg.trash.enabled && (!via_sudo || sudo_root);
    confirm(&cfg, &analysis, &cmdline, trash_allowed, via_sudo)
}

/// Shows the card, asks and acts on the answer.
fn confirm(cfg: &Config, a: &Analysis, cmdline: &str, trash_allowed: bool, via_sudo: bool) -> i32 {
    let (mut out, mut input) = match Out::tty() {
        Ok(x) => x,
        Err(_) => {
            // No terminal: impossible to confirm, cancel (fail closed).
            let mut e = Out::stderr();
            e.line(format!(
                "{} {}",
                red(sym(Sym::Err)),
                trf!(
                    "bash-guard: \"{}\" is a critical command ({}) and there is no terminal to confirm it: cancelled.",
                    "bash-guard: \"{}\" es un comando crítico ({}) y no hay terminal para confirmarlo: cancelado.",
                    cmdline,
                    a.risk.label()
                )
            ));
            audit::log(cfg, "cancel-notty", a.risk.key(), &a.category, cmdline);
            return CANCELLED;
        }
    };
    ui::configure(&cfg.general.color, cfg.general.unicode, true);
    let card = render::card(a, cmdline, cfg, out.width, &Mode::Prompt { trash: trash_allowed });
    render::render(&mut out, &card);

    let decision = loop {
        out.raw(format!("{}{}", card.prompt_prefix(), render::prompt_text(trash_allowed)));
        let answer = read_answer(&mut out, &mut input, cfg.general.prompt_timeout);
        match answer {
            None => {
                out.blank();
                break Decision::Cancel;
            }
            Some(s) => match render::parse_answer(&s, trash_allowed) {
                Some(d) => break d,
                None => {
                    let (y, n, t) = render::keys();
                    out.line(format!(
                        "    {} {}",
                        yellow(sym(Sym::Warn)),
                        if trash_allowed {
                            trf!("Please answer {}, {} or {}.", "Responde {}, {} o {}.", y, n, t)
                        } else {
                            trf!("Please answer {} or {}.", "Responde {} o {}.", y, n)
                        }
                    ));
                }
            },
        }
    };
    render::decision_line(&mut out, decision);
    match decision {
        Decision::Run => {
            audit::log(cfg, "run", a.risk.key(), &a.category, cmdline);
            RUN
        }
        Decision::Cancel => {
            audit::log(cfg, "cancel", a.risk.key(), &a.category, cmdline);
            CANCELLED
        }
        Decision::Trash => {
            let targets = a.trash.as_ref().map(|t| t.targets.clone()).unwrap_or_default();
            let ok = if via_sudo && !util::is_root() {
                trash_via_sudo(&targets, cmdline)
            } else {
                trash_targets(cfg, &mut out, &targets, cmdline, None)
            };
            audit::log(cfg, if ok { "trash" } else { "trash-failed" }, a.risk.key(), &a.category, cmdline);
            if ok {
                HANDLED
            } else {
                TRASH_FAILED
            }
        }
    }
}

/// Reads an answer from the terminal, with optional timeout (seconds).
fn read_answer(out: &mut Out, input: &mut ui::TtyIn, timeout: u64) -> Option<String> {
    if timeout == 0 {
        return input.read_line();
    }
    let Ok(tty) = std::fs::File::open("/dev/tty") else { return input.read_line() };
    let mut pfd = libc::pollfd { fd: tty.as_raw_fd(), events: libc::POLLIN, revents: 0 };
    // SAFETY: polling a valid fd we own.
    let r = unsafe { libc::poll(&mut pfd, 1, (timeout * 1000).min(i32::MAX as u64) as i32) };
    if r <= 0 {
        out.blank();
        out.line(format!(
            "    {} {}",
            yellow(sym(Sym::Warn)),
            trf!("No answer after {} s.", "Sin respuesta tras {} s.", timeout)
        ));
        return None;
    }
    input.read_line()
}

/// Moves targets to the trash in-process. Prints a summary. Returns success.
pub fn trash_targets(cfg: &Config, out: &mut Out, targets: &[PathBuf], cmdline: &str, user: Option<&str>) -> bool {
    let mut all_ok = true;
    let mut moved = Vec::new();
    for t in targets {
        let arg = t.to_string_lossy().to_string();
        match trash::put(cfg, &arg, cmdline, user) {
            Ok(item) => {
                out.line(format!(
                    "  {} {}  {}",
                    magenta(sym(Sym::Trash)),
                    util::display_path(t),
                    gray(&format!("→ {}  ({})", item.id, util::human_size(item.size)))
                ));
                moved.push(item);
            }
            Err(e) => {
                all_ok = false;
                out.line(format!("  {} {}", red(sym(Sym::Err)), e));
            }
        }
    }
    if !moved.is_empty() {
        out.blank();
        let restore_hint = if moved.len() == 1 {
            format!("bash-guard trash restore {}", moved[0].id)
        } else {
            "bash-guard trash list".to_string()
        };
        let sudo_prefix = if util::is_root() && std::env::var_os("SUDO_USER").is_some() { "sudo " } else { "" };
        out.line(format!(
            "  {} {}",
            magenta(sym(Sym::Info)),
            trf!(
                "{} item(s) in the trash for {} days. To recover: {}",
                "{} elemento(s) en la papelera durante {} días. Para recuperar: {}",
                moved.len(),
                cfg.trash.retention_days,
                bold(&format!("{}{}", sudo_prefix, restore_hint))
            )
        ));
        out.blank();
    }
    all_ok
}

/// Delegates the trash operation to `sudo bash-guard trash put`.
fn trash_via_sudo(targets: &[PathBuf], cmdline: &str) -> bool {
    let exe = std::env::current_exe().unwrap_or_else(|_| PathBuf::from("/usr/bin/bash-guard"));
    let mut cmd = Command::new("sudo");
    cmd.arg("--").arg(exe).arg("trash").arg("put").arg("--origin").arg(cmdline).arg("--");
    for t in targets {
        cmd.arg(t);
    }
    // Make sure the child writes to the terminal.
    if let Ok(tty) = std::fs::OpenOptions::new().read(true).write(true).open("/dev/tty") {
        if let (Ok(a), Ok(b), Ok(c)) = (tty.try_clone(), tty.try_clone(), tty.try_clone()) {
            cmd.stdin(a).stdout(b).stderr(c);
        }
    }
    match cmd.status() {
        Ok(s) => s.success(),
        Err(_) => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn v(s: &[&str]) -> Vec<String> {
        s.iter().map(|x| x.to_string()).collect()
    }

    #[test]
    fn sudo_parsing() {
        let s = parse_sudo(&v(&["-u", "postgres", "-E", "rm", "-rf", "x"]));
        assert_eq!(s.target_user.as_deref(), Some("postgres"));
        assert_eq!(s.command, v(&["rm", "-rf", "x"]));
        let s = parse_sudo(&v(&["rm", "x"]));
        assert_eq!(s.command, v(&["rm", "x"]));
        assert!(s.target_user.is_none());
        let s = parse_sudo(&v(&["-l"]));
        assert!(s.info_only);
        let s = parse_sudo(&v(&["--user=root", "--", "systemctl", "stop", "ssh"]));
        assert_eq!(s.command, v(&["systemctl", "stop", "ssh"]));
        let s = parse_sudo(&v(&["-e", "/etc/hosts"]));
        assert!(s.edit);
        assert_eq!(s.command, v(&["/etc/hosts"]));
        let s = parse_sudo(&v(&["FOO=1", "apt", "remove", "x"]));
        assert_eq!(s.command, v(&["apt", "remove", "x"]));
        let s = parse_sudo(&v(&["-iu", "root", "reboot"]));
        assert_eq!(s.command, v(&["reboot"]));
    }
}
