//! Small GNU-style argument parser used by the analyzers to understand the
//! command lines they inspect (short clusters, long options, `--`, values).

#[derive(Debug, Default, Clone)]
pub struct Parsed {
    /// Short flags seen (each char of a cluster).
    pub shorts: Vec<char>,
    /// Long flags seen, without the leading `--` (and without `=value`).
    pub longs: Vec<String>,
    /// Options that took a value: (`-t` / `--target`, value).
    pub values: Vec<(String, String)>,
    /// Positional operands, in order.
    pub operands: Vec<String>,
}

impl Parsed {
    pub fn has(&self, short: char, long: &str) -> bool {
        (short != '\0' && self.shorts.contains(&short)) || (!long.is_empty() && self.longs.iter().any(|l| l == long))
    }

    pub fn has_long(&self, long: &str) -> bool {
        self.longs.iter().any(|l| l == long)
    }

    pub fn has_long_prefix(&self, prefix: &str) -> bool {
        self.longs.iter().any(|l| l.starts_with(prefix))
    }

    /// Last value given for an option (short form like "-t", long like "--target").
    pub fn value(&self, short: &str, long: &str) -> Option<&str> {
        self.values
            .iter()
            .rev()
            .find(|(k, _)| (!short.is_empty() && k == short) || (!long.is_empty() && k == long))
            .map(|(_, v)| v.as_str())
    }

}

/// Parses `args`.
/// * `short_val`: short options that take a value (e.g. "tSs").
/// * `long_val`: long options that take a value (e.g. &["target-directory"]).
pub fn parse(args: &[String], short_val: &str, long_val: &[&str]) -> Parsed {
    let mut p = Parsed::default();
    let mut i = 0;
    let mut only_operands = false;
    while i < args.len() {
        let a = &args[i];
        i += 1;
        if only_operands {
            p.operands.push(a.clone());
            continue;
        }
        if a == "--" {
            only_operands = true;
            continue;
        }
        if let Some(long) = a.strip_prefix("--") {
            if let Some((k, v)) = long.split_once('=') {
                p.longs.push(k.to_string());
                p.values.push((format!("--{}", k), v.to_string()));
            } else {
                p.longs.push(long.to_string());
                if long_val.contains(&long) && i < args.len() {
                    p.values.push((format!("--{}", long), args[i].clone()));
                    i += 1;
                }
            }
            continue;
        }
        if a.len() > 1 && a.starts_with('-') {
            let chars: Vec<char> = a[1..].chars().collect();
            let mut j = 0;
            while j < chars.len() {
                let c = chars[j];
                p.shorts.push(c);
                if short_val.contains(c) {
                    let rest: String = chars[j + 1..].iter().collect();
                    if !rest.is_empty() {
                        p.values.push((format!("-{}", c), rest));
                    } else if i < args.len() {
                        p.values.push((format!("-{}", c), args[i].clone()));
                        i += 1;
                    }
                    break;
                }
                j += 1;
            }
            continue;
        }
        p.operands.push(a.clone());
    }
    p
}

/// Splits a command line into words (simple shell rules: quotes and escapes).
/// Used by `bash-guard explain "<command line>"`.
pub fn shell_split(s: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut in_word = false;
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\'' => {
                in_word = true;
                for n in chars.by_ref() {
                    if n == '\'' {
                        break;
                    }
                    cur.push(n);
                }
            }
            '"' => {
                in_word = true;
                while let Some(n) = chars.next() {
                    match n {
                        '"' => break,
                        '\\' => {
                            if let Some(&m) = chars.peek() {
                                if matches!(m, '"' | '\\' | '$' | '`') {
                                    cur.push(m);
                                    chars.next();
                                    continue;
                                }
                            }
                            cur.push('\\');
                        }
                        _ => cur.push(n),
                    }
                }
            }
            '\\' => {
                in_word = true;
                if let Some(n) = chars.next() {
                    cur.push(n);
                }
            }
            c if c.is_whitespace() => {
                if in_word {
                    out.push(std::mem::take(&mut cur));
                    in_word = false;
                }
            }
            _ => {
                in_word = true;
                cur.push(c);
            }
        }
    }
    if in_word {
        out.push(cur);
    }
    out
}

#[cfg(test)]
pub fn strings(v: &[&str]) -> Vec<String> {
    v.iter().map(|s| s.to_string()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clusters_and_values() {
        let p = parse(&strings(&["-rf", "--verbose", "-t", "dir", "a", "--", "-b"]), "t", &[]);
        assert!(p.has('r', "recursive"));
        assert!(p.has('f', ""));
        assert!(p.has_long("verbose"));
        assert_eq!(p.value("-t", ""), Some("dir"));
        assert_eq!(p.operands, vec!["a", "-b"]);
    }

    #[test]
    fn long_values() {
        let p = parse(&strings(&["--target-directory=/x", "--suffix", "~", "f"]), "", &["suffix"]);
        assert_eq!(p.value("", "--target-directory"), Some("/x"));
        assert_eq!(p.value("", "--suffix"), Some("~"));
        assert_eq!(p.operands, vec!["f"]);
    }

    #[test]
    fn split() {
        assert_eq!(shell_split(r#"rm -rf "my dir" it\'s 'a b'"#), vec!["rm", "-rf", "my dir", "it's", "a b"]);
    }
}
