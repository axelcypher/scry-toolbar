//! Command lines for `CreateProcess`/`ShellExecute`.
//!
//! Windows passes a single string to a new process; the program splits it itself. Nearly every
//! program uses the rules of the Microsoft C runtime, which [`quote`] follows: an argument with
//! spaces, tabs or quotes is wrapped in quotes, embedded quotes are escaped with a backslash, and
//! backslashes are doubled only where they precede a quote.

/// Quotes one argument.
pub fn quote(arg: &str) -> String {
    if !arg.is_empty() && !arg.contains([' ', '\t', '\n', '\u{b}', '"']) {
        return arg.to_owned();
    }
    let mut out = String::with_capacity(arg.len() + 2);
    out.push('"');
    let mut backslashes = 0usize;
    for c in arg.chars() {
        match c {
            '\\' => backslashes += 1,
            '"' => {
                // Backslashes before a quote are doubled, then the quote is escaped.
                out.extend(std::iter::repeat_n('\\', backslashes * 2 + 1));
                out.push('"');
                backslashes = 0;
            }
            _ => {
                out.extend(std::iter::repeat_n('\\', backslashes));
                backslashes = 0;
                out.push(c);
            }
        }
    }
    // Backslashes before the closing quote are doubled.
    out.extend(std::iter::repeat_n('\\', backslashes * 2));
    out.push('"');
    out
}

/// Joins arguments into a command line (without the program).
pub fn join(args: &[String]) -> String {
    args.iter().map(|a| quote(a)).collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Splits like the Microsoft C runtime (for round-trip tests).
    fn split(cmd: &str) -> Vec<String> {
        let mut args = Vec::new();
        let mut cur = String::new();
        let mut in_quotes = false;
        let mut has = false;
        let chars: Vec<char> = cmd.chars().collect();
        let mut i = 0;
        while i < chars.len() {
            let c = chars[i];
            if c == '\\' {
                let mut n = 0;
                while i < chars.len() && chars[i] == '\\' {
                    n += 1;
                    i += 1;
                }
                if i < chars.len() && chars[i] == '"' {
                    cur.extend(std::iter::repeat_n('\\', n / 2));
                    if n % 2 == 1 {
                        cur.push('"');
                        i += 1;
                    }
                } else {
                    cur.extend(std::iter::repeat_n('\\', n));
                }
                has = true;
                continue;
            }
            if c == '"' {
                in_quotes = !in_quotes;
                has = true;
            } else if (c == ' ' || c == '\t') && !in_quotes {
                if has {
                    args.push(std::mem::take(&mut cur));
                    has = false;
                }
            } else {
                cur.push(c);
                has = true;
            }
            i += 1;
        }
        if has {
            args.push(cur);
        }
        args
    }

    #[test]
    fn simple_arguments_stay_unquoted() {
        assert_eq!(quote("--flag"), "--flag");
        assert_eq!(quote(r"C:\path\file.txt"), r"C:\path\file.txt");
    }

    #[test]
    fn quoting_rules() {
        assert_eq!(quote(""), "\"\"");
        assert_eq!(quote("a b"), "\"a b\"");
        assert_eq!(quote(r#"say "hi""#), r#""say \"hi\"""#);
        assert_eq!(quote(r"C:\dir with space\"), r#""C:\dir with space\\""#);
        assert_eq!(quote(r#"a\"b"#), r#""a\\\"b""#);
    }

    #[test]
    fn round_trips_through_the_crt_rules() {
        let cases: Vec<Vec<String>> = vec![
            vec!["plain".into(), "two words".into(), "".into()],
            vec![r#"q"uote"#.into(), r"trailing\".into(), r"C:\a b\".into()],
            vec![r#"\\""#.into(), "tab\there".into(), "ümlaut ✓".into()],
        ];
        for args in cases {
            assert_eq!(split(&join(&args)), args);
        }
    }
}
