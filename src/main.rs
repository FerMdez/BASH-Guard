//! bash-guard — interactive safety net for critical Bash commands.

mod analysis;
mod args;
mod audit;
mod cli;
mod config;
mod guard;
mod i18n;
mod render;
mod shell;
mod trash;
mod ui;
mod util;

fn main() {
    // Restore default SIGPIPE behaviour (e.g. `bash-guard rules | head`).
    // SAFETY: setting a signal disposition at start-up.
    unsafe {
        libc::signal(libc::SIGPIPE, libc::SIG_DFL);
    }
    let args: Vec<String> = std::env::args().skip(1).collect();
    let code = cli::run(args);
    std::process::exit(code);
}
