//! Minimal bilingual (English / Spanish) support.
//!
//! Every user-facing string is written inline with both translations using the
//! [`tr!`](crate::tr) and [`trf!`](crate::trf) macros. The active language is a
//! process-wide flag set once at start-up from the master configuration file.

use std::sync::atomic::{AtomicBool, Ordering};

static SPANISH: AtomicBool = AtomicBool::new(false);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lang {
    En,
    Es,
}

impl Lang {
    /// Parses a language name or code ("en", "es", "english", "español"...).
    pub fn parse(s: &str) -> Option<Lang> {
        let s = s.trim().to_lowercase();
        match s.as_str() {
            "en" | "eng" | "english" | "ingles" | "inglés" => Some(Lang::En),
            "es" | "spa" | "spanish" | "espanol" | "español" | "castellano" => Some(Lang::Es),
            _ => None,
        }
    }

    pub fn code(self) -> &'static str {
        match self {
            Lang::En => "en",
            Lang::Es => "es",
        }
    }
}

pub fn set_lang(lang: Lang) {
    SPANISH.store(lang == Lang::Es, Ordering::Relaxed);
}

pub fn current() -> Lang {
    if is_es() {
        Lang::Es
    } else {
        Lang::En
    }
}

pub fn is_es() -> bool {
    SPANISH.load(Ordering::Relaxed)
}

/// Returns the language implied by a locale string such as `es_ES.UTF-8`.
/// `C` / `POSIX` locales carry no language information and return `None`.
fn lang_from_locale(value: &str) -> Option<Lang> {
    let v = value.trim().trim_matches(|c| c == '"' || c == '\'');
    if v.is_empty() || v == "C" || v == "POSIX" || v.starts_with("C.") {
        return None;
    }
    if v.to_ascii_lowercase().starts_with("es") {
        Some(Lang::Es)
    } else {
        Some(Lang::En)
    }
}

/// Detects the system language: environment first (LC_ALL, LC_MESSAGES, LANG,
/// LANGUAGE) and then the system-wide locale files. Defaults to English.
pub fn detect_system_lang() -> Lang {
    for var in ["LC_ALL", "LC_MESSAGES", "LANG"] {
        if let Ok(v) = std::env::var(var) {
            if let Some(lang) = lang_from_locale(&v) {
                return lang;
            }
        }
    }
    if let Ok(v) = std::env::var("LANGUAGE") {
        for part in v.split(':') {
            if let Some(lang) = lang_from_locale(part) {
                return lang;
            }
        }
    }
    for file in ["/etc/default/locale", "/etc/locale.conf"] {
        if let Ok(text) = std::fs::read_to_string(file) {
            for key in ["LC_ALL", "LC_MESSAGES", "LANG"] {
                for line in text.lines() {
                    let line = line.trim();
                    if let Some(rest) = line.strip_prefix(key).and_then(|r| r.strip_prefix('=')) {
                        if let Some(lang) = lang_from_locale(rest) {
                            return lang;
                        }
                    }
                }
            }
        }
    }
    Lang::En
}

/// Picks the English or Spanish variant of a string (no formatting).
#[macro_export]
macro_rules! tr {
    ($en:expr, $es:expr $(,)?) => {
        if $crate::i18n::is_es() {
            $es
        } else {
            $en
        }
    };
}

/// Like `format!`, with one format string per language.
#[macro_export]
macro_rules! trf {
    ($en:literal, $es:literal $(, $arg:expr)* $(,)?) => {
        if $crate::i18n::is_es() {
            format!($es $(, $arg)*)
        } else {
            format!($en $(, $arg)*)
        }
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_languages() {
        assert_eq!(Lang::parse("ES"), Some(Lang::Es));
        assert_eq!(Lang::parse("Español"), Some(Lang::Es));
        assert_eq!(Lang::parse("en"), Some(Lang::En));
        assert_eq!(Lang::parse("fr"), None);
    }

    #[test]
    fn locale_detection() {
        assert_eq!(lang_from_locale("es_ES.UTF-8"), Some(Lang::Es));
        assert_eq!(lang_from_locale("en_US.UTF-8"), Some(Lang::En));
        assert_eq!(lang_from_locale("C.UTF-8"), None);
        assert_eq!(lang_from_locale("\"es_MX.UTF-8\""), Some(Lang::Es));
    }
}
