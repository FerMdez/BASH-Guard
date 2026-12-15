//! Terminal presentation helpers: colors, glyphs (Unicode with ASCII fallback),
//! text wrapping, card/panel rendering and controlling-terminal I/O.

use std::fs::{File, OpenOptions};
use std::io::{self, BufRead, BufReader, Write};
use std::os::unix::io::AsRawFd;
use std::sync::atomic::{AtomicBool, Ordering};

static COLOR: AtomicBool = AtomicBool::new(false);
static UNICODE: AtomicBool = AtomicBool::new(true);

/// Configures color and glyph output.
/// `color_mode`: "auto" | "always" | "never"; `is_tty`: whether the sink is a terminal.
pub fn configure(color_mode: &str, unicode: bool, is_tty: bool) {
    let no_color = std::env::var_os("NO_COLOR").map(|v| !v.is_empty()).unwrap_or(false);
    let dumb = std::env::var("TERM").map(|t| t == "dumb").unwrap_or(false);
    let on = match color_mode.trim().to_ascii_lowercase().as_str() {
        "always" | "yes" | "true" | "on" => true,
        "never" | "no" | "false" | "off" => false,
        _ => is_tty && !no_color && !dumb,
    };
    COLOR.store(on, Ordering::Relaxed);
    UNICODE.store(unicode && !dumb, Ordering::Relaxed);
}

pub fn color_on() -> bool {
    COLOR.load(Ordering::Relaxed)
}

pub fn uni() -> bool {
    UNICODE.load(Ordering::Relaxed)
}

pub fn paint(code: &str, s: &str) -> String {
    if color_on() && !s.is_empty() {
        format!("\x1b[{}m{}\x1b[0m", code, s)
    } else {
        s.to_string()
    }
}

pub fn bold(s: &str) -> String {
    paint("1", s)
}
pub fn dim(s: &str) -> String {
    paint("2", s)
}
pub fn red(s: &str) -> String {
    paint("1;91", s)
}
pub fn green(s: &str) -> String {
    paint("1;92", s)
}
pub fn yellow(s: &str) -> String {
    paint("1;93", s)
}
pub fn magenta(s: &str) -> String {
    paint("1;95", s)
}
pub fn cyan(s: &str) -> String {
    paint("1;96", s)
}
pub fn gray(s: &str) -> String {
    paint("90", s)
}

/// Glyphs with ASCII fallbacks.
#[derive(Clone, Copy)]
pub enum Sym {
    Ok,
    Err,
    Warn,
    Info,
    Arrow,
    Bullet,
    Trash,
    Shield,
    Sim,
    BranchEnd,
    Tip,
}

pub fn sym(s: Sym) -> &'static str {
    let u = uni();
    match s {
        Sym::Ok => if u { "✔" } else { "[ok]" },
        Sym::Err => if u { "✖" } else { "[x]" },
        Sym::Warn => if u { "▲" } else { "[!]" },
        Sym::Info => if u { "ℹ" } else { "[i]" },
        Sym::Arrow => if u { "➜" } else { "->" },
        Sym::Bullet => if u { "•" } else { "*" },
        Sym::Trash => if u { "♻" } else { "[~]" },
        Sym::Shield => if u { "◆" } else { "#" },
        Sym::Sim => if u { "◉" } else { "(o)" },
        Sym::BranchEnd => if u { "└" } else { "`-" },
        Sym::Tip => if u { "✦" } else { "+" },
    }
}

fn horiz() -> &'static str {
    if uni() {
        "─"
    } else {
        "-"
    }
}

/// Width of a string as displayed (ANSI escape sequences are ignored).
pub fn visible_width(s: &str) -> usize {
    let mut width = 0;
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\x1b' {
            if chars.peek() == Some(&'[') {
                chars.next();
                for n in chars.by_ref() {
                    if n.is_ascii_alphabetic() {
                        break;
                    }
                }
            }
            continue;
        }
        width += char_width(c);
    }
    width
}

fn char_width(c: char) -> usize {
    let cp = c as u32;
    if cp < 0x20 || (0x300..0x370).contains(&cp) || cp == 0x200b {
        return 0;
    }
    let wide = (0x1100..=0x115f).contains(&cp)
        || (0x2e80..=0xa4cf).contains(&cp)
        || (0xac00..=0xd7a3).contains(&cp)
        || (0xf900..=0xfaff).contains(&cp)
        || (0xfe30..=0xfe4f).contains(&cp)
        || (0xff00..=0xff60).contains(&cp)
        || (0xffe0..=0xffe6).contains(&cp)
        || (0x1f300..=0x1faff).contains(&cp)
        || (0x20000..=0x3fffd).contains(&cp);
    if wide {
        2
    } else {
        1
    }
}

/// Pads a (possibly colored) string with spaces up to `width` visible columns.
pub fn pad(s: &str, width: usize) -> String {
    let w = visible_width(s);
    if w >= width {
        s.to_string()
    } else {
        format!("{}{}", s, " ".repeat(width - w))
    }
}

/// Truncates plain text to `max` columns, adding an ellipsis.
pub fn truncate(s: &str, max: usize) -> String {
    if visible_width(s) <= max {
        return s.to_string();
    }
    let ell = if uni() { "…" } else { "..." };
    let keep = max.saturating_sub(visible_width(ell));
    let mut out = String::new();
    let mut w = 0;
    for c in s.chars() {
        let cw = char_width(c);
        if w + cw > keep {
            break;
        }
        w += cw;
        out.push(c);
    }
    out.push_str(ell);
    out
}

/// Greedy word wrap; works with strings that contain ANSI colors.
pub fn wrap(text: &str, width: usize) -> Vec<String> {
    let width = width.max(10);
    let mut lines = Vec::new();
    for paragraph in text.split('\n') {
        let mut cur = String::new();
        let mut cur_w = 0;
        for word in paragraph.split(' ') {
            if word.is_empty() {
                continue;
            }
            let ww = visible_width(word);
            if cur_w > 0 && cur_w + 1 + ww > width {
                lines.push(std::mem::take(&mut cur));
                cur_w = 0;
            }
            if ww > width && cur_w == 0 {
                // Hard-split very long words (paths, URLs...).
                let mut chunk = String::new();
                let mut cw = 0;
                for c in word.chars() {
                    let w = char_width(c);
                    if cw + w > width {
                        lines.push(std::mem::take(&mut chunk));
                        cw = 0;
                    }
                    chunk.push(c);
                    cw += w;
                }
                cur = chunk;
                cur_w = cw;
                continue;
            }
            if cur_w > 0 {
                cur.push(' ');
                cur_w += 1;
            }
            cur.push_str(word);
            cur_w += ww;
        }
        lines.push(cur);
    }
    carry_styles(lines)
}

/// Makes every wrapped line self-contained regarding ANSI SGR styles: styles
/// still active at the end of a line are reset there and re-opened at the
/// start of the next one. Without this, anything printed before a
/// continuation line (e.g. a colored gutter ending in `\x1b[0m`) would cancel
/// the color of the wrapped text.
fn carry_styles(lines: Vec<String>) -> Vec<String> {
    let mut active: Vec<String> = Vec::new();
    let mut out = Vec::with_capacity(lines.len());
    for line in lines {
        let mut fixed: String = active.concat();
        fixed.push_str(&line);
        let mut chars = line.chars().peekable();
        while let Some(c) = chars.next() {
            if c != '\x1b' || chars.peek() != Some(&'[') {
                continue;
            }
            chars.next();
            let mut seq = String::from("\x1b[");
            let mut fin = ' ';
            for n in chars.by_ref() {
                seq.push(n);
                if n.is_ascii_alphabetic() {
                    fin = n;
                    break;
                }
            }
            if fin != 'm' {
                continue;
            }
            if seq == "\x1b[0m" || seq == "\x1b[m" {
                active.clear();
            } else {
                active.push(seq);
            }
        }
        if !active.is_empty() {
            fixed.push_str("\x1b[0m");
        }
        out.push(fixed);
    }
    out
}

/// Terminal width for the given file descriptor (defaults to 80).
pub fn term_width_fd(fd: i32) -> usize {
    // SAFETY: TIOCGWINSZ only writes into the provided winsize struct.
    unsafe {
        let mut ws: libc::winsize = std::mem::zeroed();
        if libc::ioctl(fd, libc::TIOCGWINSZ, &mut ws) == 0 && ws.ws_col > 0 {
            return ws.ws_col as usize;
        }
    }
    std::env::var("COLUMNS")
        .ok()
        .and_then(|c| c.parse().ok())
        .unwrap_or(80)
}

pub fn is_tty(fd: i32) -> bool {
    // SAFETY: isatty has no memory-safety preconditions.
    unsafe { libc::isatty(fd) == 1 }
}

/// Output sink: standard output or the controlling terminal.
pub struct Out {
    w: Box<dyn Write>,
    pub width: usize,
}

impl Out {
    pub fn stdout() -> Out {
        let width = term_width_fd(1).clamp(50, 110);
        Out { w: Box::new(io::stdout()), width }
    }

    pub fn stderr() -> Out {
        let width = term_width_fd(2).clamp(50, 110);
        Out { w: Box::new(io::stderr()), width }
    }

    /// Opens /dev/tty for interactive prompting.
    pub fn tty() -> io::Result<(Out, TtyIn)> {
        let f = OpenOptions::new().read(true).write(true).open("/dev/tty")?;
        let width = term_width_fd(f.as_raw_fd()).clamp(50, 110);
        let r = f.try_clone()?;
        Ok((Out { w: Box::new(f), width }, TtyIn { r: BufReader::new(r) }))
    }

    pub fn line<S: AsRef<str>>(&mut self, s: S) {
        let _ = writeln!(self.w, "{}", s.as_ref());
    }

    pub fn raw<S: AsRef<str>>(&mut self, s: S) {
        let _ = write!(self.w, "{}", s.as_ref());
        let _ = self.w.flush();
    }

    pub fn blank(&mut self) {
        self.line("");
    }

}

pub struct TtyIn {
    r: BufReader<File>,
}

impl TtyIn {
    /// Reads a line; `None` on EOF / error (treated as "No" by callers).
    pub fn read_line(&mut self) -> Option<String> {
        let mut s = String::new();
        match self.r.read_line(&mut s) {
            Ok(0) | Err(_) => None,
            Ok(_) => Some(s.trim().to_string()),
        }
    }
}

// ---------------------------------------------------------------------------
// Card rendering (left-gutter panels)
// ---------------------------------------------------------------------------

/// A panel drawn with a colored left gutter. Robust against wide glyphs
/// because it never needs a right border.
pub struct Card {
    pub color: &'static str,
    pub width: usize,
    lines: Vec<String>,
}

impl Card {
    pub fn new(color: &'static str, width: usize) -> Card {
        Card { color, width: width.clamp(50, 110), lines: Vec::new() }
    }

    fn gutter(&self) -> String {
        paint(self.color, if uni() { "│" } else { "|" })
    }

    /// `╭─ title ────────── right`
    pub fn top(&mut self, title: &str, right: &str) {
        let start = if uni() { "╭─" } else { "+-" };
        let used = visible_width(start) + 1 + visible_width(title) + 2 + visible_width(right) + 1;
        let fill = self.width.saturating_sub(used).max(3);
        self.lines.push(format!(
            "{} {} {} {}",
            paint(self.color, start),
            title,
            paint(self.color, &horiz().repeat(fill)),
            right
        ));
    }

    pub fn blank(&mut self) {
        self.lines.push(self.gutter());
    }

    pub fn text(&mut self, s: &str) {
        let avail = self.width.saturating_sub(4);
        for l in wrap(s, avail) {
            self.lines.push(format!("{}  {}", self.gutter(), l));
        }
    }

    pub fn heading(&mut self, icon: &str, title: &str) {
        self.lines.push(format!("{}  {} {}", self.gutter(), icon, bold(title)));
    }

    /// Bulleted, wrapped item with hanging indentation.
    pub fn item(&mut self, indent: usize, bullet: &str, text: &str) {
        let lead = 4 + indent * 3;
        let bw = visible_width(bullet);
        let avail = self.width.saturating_sub(lead + bw + 1).max(20);
        for (i, l) in wrap(text, avail).into_iter().enumerate() {
            if i == 0 {
                self.lines.push(format!("{}{}{} {}", self.gutter(), " ".repeat(lead - 1), bullet, l));
            } else {
                self.lines.push(format!("{}{}{}", self.gutter(), " ".repeat(lead + bw), l));
            }
        }
    }

    pub fn separator(&mut self) {
        let c = if uni() { "├" } else { "+" };
        self.lines.push(paint(self.color, &format!("{}{}", c, horiz().repeat(self.width - 1))));
    }

    /// Final prompt line (no newline).
    pub fn prompt_prefix(&self) -> String {
        paint(self.color, if uni() { "╰─▶ " } else { "+-> " })
    }

    pub fn render(&self, out: &mut Out) {
        for l in &self.lines {
            out.line(l);
        }
    }
}

/// Simple aligned table (used by `trash list`, `rules`...).
pub fn table(out: &mut Out, headers: &[&str], rows: &[Vec<String>], indent: usize) {
    let cols = headers.len();
    let mut widths: Vec<usize> = headers.iter().map(|h| visible_width(h)).collect();
    for r in rows {
        for (i, c) in r.iter().enumerate().take(cols) {
            widths[i] = widths[i].max(visible_width(c));
        }
    }
    let pre = " ".repeat(indent);
    let head: Vec<String> = headers
        .iter()
        .enumerate()
        .map(|(i, h)| pad(&bold(h), widths[i]))
        .collect();
    out.line(format!("{}{}", pre, head.join("  ")));
    let total: usize = widths.iter().sum::<usize>() + 2 * cols.saturating_sub(1);
    out.line(format!("{}{}", pre, gray(&horiz().repeat(total))));
    for r in rows {
        let cells: Vec<String> = r
            .iter()
            .enumerate()
            .take(cols)
            .map(|(i, c)| if i + 1 == cols { c.clone() } else { pad(c, widths[i]) })
            .collect();
        out.line(format!("{}{}", pre, cells.join("  ")));
    }
}

/// Standard one-line banner used by CLI subcommands.
pub fn banner(out: &mut Out, subtitle: &str) {
    out.blank();
    out.line(format!(
        "  {} {}  {}",
        cyan(sym(Sym::Shield)),
        bold(&cyan("bash-guard")),
        gray(subtitle)
    ));
    out.blank();
}

pub fn ok_line(out: &mut Out, msg: &str) {
    out.line(format!("  {} {}", green(sym(Sym::Ok)), msg));
}

pub fn err_line(out: &mut Out, msg: &str) {
    out.line(format!("  {} {}", red(sym(Sym::Err)), msg));
}

pub fn warn_line(out: &mut Out, msg: &str) {
    out.line(format!("  {} {}", yellow(sym(Sym::Warn)), msg));
}

pub fn info_line(out: &mut Out, msg: &str) {
    out.line(format!("  {} {}", cyan(sym(Sym::Info)), msg));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn width_ignores_ansi() {
        assert_eq!(visible_width("\x1b[1;91mhello\x1b[0m"), 5);
        assert_eq!(visible_width("añb"), 3);
    }

    #[test]
    fn wraps_words() {
        let w = wrap("one two three four five six", 13);
        assert_eq!(w, vec!["one two three", "four five six"]);
        let w = wrap("alpha beta gamma", 10);
        assert_eq!(w, vec!["alpha beta", "gamma"]);
    }

    #[test]
    fn wrap_carries_colors_across_lines() {
        let w = wrap("\x1b[90mone two three four\x1b[0m", 10);
        assert_eq!(w, vec!["\x1b[90mone two\x1b[0m", "\x1b[90mthree four\x1b[0m"]);
        for l in &w {
            assert!(visible_width(l) <= 10);
        }
    }

    #[test]
    fn truncates() {
        UNICODE.store(false, Ordering::Relaxed);
        assert_eq!(truncate("abcdefghij", 6), "abc...");
    }
}
