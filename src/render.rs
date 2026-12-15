//! Renders an [`Analysis`] as a visual warning card.

use crate::analysis::{category_label, Analysis, Tone};
use crate::config::Config;
use crate::tr;
use crate::trf;
use crate::ui::{self, bold, cyan, gray, green, magenta, paint, red, sym, yellow, Card, Out, Sym};
use crate::util;

pub enum Mode {
    /// Interactive confirmation (shows the options).
    Prompt { trash: bool },
    /// `bash-guard explain`: information only.
    Explain,
}

fn tone_text(t: Tone, s: &str) -> String {
    match t {
        Tone::Bad => paint("91", s),
        Tone::Warn => paint("93", s),
        Tone::Good => paint("92", s),
        Tone::Muted => gray(s),
        Tone::Normal => s.to_string(),
    }
}

fn tone_bullet(indent: usize, t: Tone) -> String {
    let glyph = match indent {
        0 => sym(Sym::Arrow),
        1 => sym(Sym::Bullet),
        2 => sym(Sym::BranchEnd),
        _ => " ",
    };
    match t {
        Tone::Bad => red(glyph),
        Tone::Warn => yellow(glyph),
        Tone::Good => green(glyph),
        _ => gray(glyph),
    }
}

/// Builds the card. The caller renders it and, in prompt mode, prints the prompt.
pub fn card(a: &Analysis, cmdline: &str, cfg: &Config, width: usize, mode: &Mode) -> Card {
    let color = a.risk.color();
    let mut c = Card::new(color, width);
    let title = format!("{} {}", cyan(sym(Sym::Shield)), bold(&cyan("bash-guard")));
    let right = format!("{} {}", paint(color, &a.risk.meter()), paint(color, a.risk.label()));
    c.top(&title, &right);
    c.blank();

    // Command line.
    let user = util::current_user();
    let host = util::hostname();
    let prompt_char = if util::is_root() || cmdline.starts_with("sudo ") { "#" } else { "$" };
    c.text(&format!("{} {} {}", gray(&format!("{}@{}", user, host)), gray(prompt_char), bold(cmdline)));
    c.blank();

    // What it will do.
    c.heading(&yellow(sym(Sym::Warn)), tr!("WHAT THIS COMMAND WILL DO", "QUÉ VA A HACER ESTE COMANDO"));
    c.item(1, &paint(color, sym(Sym::Arrow)), &bold(&a.action));
    for s in &a.summary {
        c.item(1, &gray(sym(Sym::Bullet)), &gray(s));
    }

    // Simulation.
    if !a.effects.is_empty() {
        c.blank();
        c.heading(&magenta(sym(Sym::Sim)), tr!("SIMULATION — what would happen", "SIMULACIÓN — qué pasaría"));
        for e in &a.effects {
            c.item(e.indent.max(1) + if e.indent == 0 { 0 } else { 0 }, &tone_bullet(e.indent, e.tone), &tone_text(e.tone, &e.text));
        }
    }

    // Warnings.
    if !a.warnings.is_empty() {
        c.blank();
        c.heading(&red(sym(Sym::Warn)), tr!("WARNINGS", "ADVERTENCIAS"));
        for w in &a.warnings {
            c.item(1, &red(sym(Sym::Err)), &yellow(w));
        }
    }

    // Tips.
    if !a.tips.is_empty() {
        c.blank();
        c.heading(&cyan(sym(Sym::Tip)), tr!("TIPS", "CONSEJOS"));
        for t in &a.tips {
            c.item(1, &cyan(sym(Sym::Tip)), t);
        }
    }

    c.blank();
    let mut meta = vec![
        trf!("category: {}", "categoría: {}", category_label(&a.category)),
        trf!("user: {}", "usuario: {}", user),
        trf!("host: {}", "equipo: {}", host),
    ];
    if let Some(s) = util::ssh_session() {
        meta.push(trf!("SSH from {}", "SSH desde {}", s.client_ip));
    }
    c.text(&gray(&meta.join(" · ")));

    match mode {
        Mode::Prompt { trash } => {
            c.separator();
            c.heading(&cyan(sym(Sym::Info)), tr!(" CHOOSE AN OPTION", " ELIGE UNA OPCIÓN"));
            let (y, n, t) = keys();
            c.item(1, &green(&format!("[{}]", y)), &trf!(
                "{} — run the command exactly as typed",
                "{} — ejecutar el comando tal y como se ha escrito",
                bold(tr!("Yes", "Sí"))
            ));
            c.item(1, &red(&format!("[{}]", n.to_uppercase())), &trf!(
                "{} — cancel it completely; nothing is executed {}",
                "{} — cancelarlo por completo; no se ejecuta nada {}",
                bold("No"),
                gray(tr!("(default, just press ENTER)", "(por defecto, pulsa ENTER)"))
            ));
            if *trash {
                let days = cfg.trash.retention_days;
                c.item(1, &magenta(&format!("[{}]", t)), &trf!(
                    "{} — instead of deleting, MOVE the items to the bash-guard recycle bin ({}). You can get them back with `bash-guard trash restore` for {} days; after that they are deleted automatically.",
                    "{} — en vez de borrar, MOVER los elementos a la papelera de bash-guard ({}). Podrás recuperarlos con `bash-guard trash restore` durante {} días; después se eliminan automáticamente.",
                    bold(tr!("Trash", "Papelera")),
                    cfg.trash.dir,
                    days
                ));
            }
        }
        Mode::Explain => {
            c.separator();
            c.text(&gray(tr!(
                "Explain mode: nothing has been executed. When typed in a guarded shell, this command asks for confirmation.",
                "Modo explicación: no se ha ejecutado nada. Escrito en una shell protegida, este comando pedirá confirmación."
            )));
        }
    }
    c
}

/// Keys for yes / no / trash in the current language.
pub fn keys() -> (&'static str, &'static str, &'static str) {
    if crate::i18n::is_es() {
        ("s", "n", "p")
    } else {
        ("y", "n", "t")
    }
}

/// Text of the prompt line.
pub fn prompt_text(trash: bool) -> String {
    let (y, n, t) = keys();
    let choices = if trash {
        format!("{}/{}/{}", green(y), red(&n.to_uppercase()), magenta(t))
    } else {
        format!("{}/{}", green(y), red(&n.to_uppercase()))
    };
    format!("{} [{}]: ", bold(tr!("Continue?", "¿Continuar?")), choices)
}

pub fn render(out: &mut Out, c: &Card) {
    out.blank();
    c.render(out);
}

/// Line shown after the decision.
pub fn decision_line(out: &mut Out, decision: Decision) {
    match decision {
        Decision::Run => out.line(format!(
            "  {} {}",
            green(sym(Sym::Ok)),
            green(tr!("Confirmed. Running the command…", "Confirmado. Ejecutando el comando…"))
        )),
        Decision::Cancel => out.line(format!(
            "  {} {}",
            red(sym(Sym::Err)),
            red(tr!(" Cancelled. Nothing has been executed.", " Cancelado. No se ha ejecutado nada."))
        )),
        Decision::Trash => out.line(format!(
            "  {} {}",
            magenta(sym(Sym::Trash)),
            magenta(tr!("Moving to the trash instead of deleting…", "Moviendo a la papelera en lugar de borrar…"))
        )),
    }
    out.blank();
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Decision {
    Run,
    Cancel,
    Trash,
}

/// Interprets an answer. `None` = invalid (ask again).
pub fn parse_answer(s: &str, trash: bool) -> Option<Decision> {
    let s = s.trim().to_lowercase();
    match s.as_str() {
        "" | "n" | "no" | "c" | "cancel" | "cancelar" => Some(Decision::Cancel),
        "y" | "yes" | "s" | "si" | "sí" => Some(Decision::Run),
        "t" | "trash" | "p" | "papelera" if trash => Some(Decision::Trash),
        _ => None,
    }
}

/// Compact "not critical" message for `explain`.
pub fn not_critical(out: &mut Out, cmdline: &str, guarded: Option<&str>) {
    let _ = ui::uni();
    out.blank();
    out.line(format!("  {} {}", gray("$"), bold(cmdline)));
    out.blank();
    match guarded {
        Some(cat) => out.line(format!(
            "  {} {}",
            green(sym(Sym::Ok)),
            trf!(
                "Guarded command ({}), but this invocation is not considered critical: it runs without asking.",
                "Comando vigilado ({}), pero esta invocación no se considera crítica: se ejecuta sin preguntar.",
                category_label(cat)
            )
        )),
        None => out.line(format!(
            "  {} {}",
            green(sym(Sym::Ok)),
            tr!(
                "Not in the list of critical commands: it runs without asking.",
                "No está en la lista de comandos críticos: se ejecuta sin preguntar."
            )
        )),
    }
    out.blank();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn answers() {
        assert_eq!(parse_answer("", true), Some(Decision::Cancel));
        assert_eq!(parse_answer("Y", false), Some(Decision::Run));
        assert_eq!(parse_answer("sí", false), Some(Decision::Run));
        assert_eq!(parse_answer("t", true), Some(Decision::Trash));
        assert_eq!(parse_answer("t", false), None);
        assert_eq!(parse_answer("maybe", true), None);
    }
}
