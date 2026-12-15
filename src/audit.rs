//! Audit trail through syslog / journald (`journalctl -t bash-guard`).

use std::ffi::CString;

use crate::config::Config;
use crate::util;

static IDENT: &[u8] = b"bash-guard\0";

/// Logs a decision. Never fails (errors are ignored).
pub fn log(cfg: &Config, decision: &str, risk: &str, category: &str, command: &str) {
    if !cfg.audit.syslog {
        return;
    }
    let tty = std::fs::read_link("/proc/self/fd/0")
        .map(|p| p.display().to_string())
        .unwrap_or_else(|_| "-".into());
    let sudo_user = std::env::var("SUDO_USER").ok();
    let user = util::current_user();
    let who = match sudo_user {
        Some(s) if s != user => format!("{} (sudo from {})", user, s),
        _ => user,
    };
    let ssh = util::ssh_session().map(|s| format!(" ssh_from={}", s.client_ip)).unwrap_or_default();
    let msg = format!(
        "decision={} risk={} category={} user=\"{}\" tty={} cwd=\"{}\"{} cmd=\"{}\"",
        decision,
        risk,
        category,
        who,
        tty,
        util::cwd().display(),
        ssh,
        command.replace('"', "\\\"")
    );
    send(&msg);
}

pub fn send(msg: &str) {
    let Ok(c) = CString::new(msg.replace('\0', "")) else { return };
    // SAFETY: IDENT is a static NUL-terminated string that lives forever;
    // the format string is a constant "%s".
    unsafe {
        libc::openlog(IDENT.as_ptr() as *const libc::c_char, libc::LOG_PID, libc::LOG_AUTHPRIV);
        libc::syslog(libc::LOG_NOTICE, b"%s\0".as_ptr() as *const libc::c_char, c.as_ptr());
        libc::closelog();
    }
}
