//! Expression evaluation.
//!
//! Grammar (lowest precedence first):
//!
//! ```text
//! sum     = product (("+" | "-") product)*      a + b% means a · (1 + b/100)
//! product = unary (("*" | "/" | "mod" | "of") unary)*
//! unary   = ("-" | "+") unary | power           so -2^2 = -(2^2)
//! power   = postfix ("^" unary)?                right-associative
//! postfix = primary "%"?
//! primary = number | constant | function "(" args ")" | function unary | "(" sum ")"
//! ```
//!
//! Functions of one argument also work without parentheses: `sqrt 2`, `sin pi`.
//!
//! Numbers: in English `1.5` and `1,000`; in German `1,5` and `1.000`, and `1.5` as well. A
//! separator groups thousands when exactly three digits follow and the digits before it are one
//! to three without a leading zero (`1.000`, not `0.125`) or a group themselves; any other German
//! dot is a decimal point.

use super::Locale;

/// Why an input could not be calculated.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum CalcError {
    #[error("not a calculation")]
    Syntax,
    #[error("the result is not a finite number")]
    NotFinite,
    #[error("the expression is too long or too deeply nested")]
    TooComplex,
}

const MAX_TOKENS: usize = 256;
const MAX_DEPTH: usize = 48;

#[derive(Debug, Clone, PartialEq)]
enum Tok {
    Num(f64),
    Ident(String),
    Op(char),
    LParen,
    RParen,
    Sep,
}

/// Whether `chars[at]` is a thousands separator: exactly three digits follow, then no digit.
fn groups_thousands(chars: &[char], at: usize) -> bool {
    (1..=3).all(|k| chars.get(at + k).is_some_and(char::is_ascii_digit))
        && chars.get(at + 4).is_none_or(|c| !c.is_ascii_digit())
}

fn tokenize(input: &str, locale: Locale) -> Result<Vec<Tok>, CalcError> {
    let chars: Vec<char> = input.chars().collect();
    let mut out = Vec::new();
    let mut i = 0;
    // Inside parentheses an English comma separates arguments (`max(1,000)` stays two numbers).
    let mut depth = 0usize;
    while i < chars.len() {
        let c = chars[i];
        if out.len() > MAX_TOKENS {
            return Err(CalcError::TooComplex);
        }
        if c.is_whitespace() {
            i += 1;
            continue;
        }
        // 0x / 0b / 0o literals
        if c == '0'
            && i + 1 < chars.len()
            && matches!(chars[i + 1], 'x' | 'X' | 'b' | 'B' | 'o' | 'O')
        {
            let radix = match chars[i + 1] {
                'x' | 'X' => 16,
                'b' | 'B' => 2,
                _ => 8,
            };
            let mut j = i + 2;
            let mut digits = String::new();
            while j < chars.len() && (chars[j].is_digit(radix) || chars[j] == '_') {
                if chars[j] != '_' {
                    digits.push(chars[j]);
                }
                j += 1;
            }
            if !digits.is_empty() && (j >= chars.len() || !chars[j].is_alphanumeric()) {
                let v = i128::from_str_radix(&digits, radix).map_err(|_| CalcError::Syntax)?;
                #[allow(clippy::cast_precision_loss)]
                out.push(Tok::Num(v as f64));
                i = j;
                continue;
            }
        }
        let (decimal, thousands) = match locale {
            Locale::En => ('.', ','),
            Locale::De => (',', '.'),
        };
        // German input often uses the dot as well ("1.5"); a dot that groups thousands is taken
        // as that first.
        let is_decimal = |d: char| d == decimal || (locale == Locale::De && d == '.');
        if c.is_ascii_digit()
            || (is_decimal(c) && chars.get(i + 1).is_some_and(char::is_ascii_digit))
        {
            let mut s = String::new();
            let mut j = i;
            let mut seen_decimal = false;
            // A thousands separator was seen: later groups need no check of what is before them.
            let mut grouped = false;
            while j < chars.len() {
                let d = chars[j];
                if d.is_ascii_digit() {
                    s.push(d);
                } else if d == '_' && chars.get(j + 1).is_some_and(char::is_ascii_digit) {
                    // digit separator
                } else if d == thousands
                    && !seen_decimal
                    && (locale == Locale::De || depth == 0)
                    && groups_thousands(&chars, j)
                    && (grouped || ((1..=3).contains(&s.len()) && !s.starts_with('0')))
                {
                    // thousands separator
                    grouped = true;
                } else if is_decimal(d)
                    && !seen_decimal
                    && chars.get(j + 1).is_some_and(char::is_ascii_digit)
                {
                    s.push('.');
                    seen_decimal = true;
                } else if (d == 'e' || d == 'E')
                    && !s.is_empty()
                    && (chars.get(j + 1).is_some_and(char::is_ascii_digit)
                        || (matches!(chars.get(j + 1), Some('+' | '-'))
                            && chars.get(j + 2).is_some_and(char::is_ascii_digit)))
                {
                    s.push('e');
                    if let Some(sign @ ('+' | '-')) = chars.get(j + 1) {
                        s.push(*sign);
                        j += 1;
                    }
                } else {
                    break;
                }
                j += 1;
            }
            out.push(Tok::Num(s.parse().map_err(|_| CalcError::Syntax)?));
            i = j;
            continue;
        }
        if c.is_alphabetic() || c == '°' || c == 'π' {
            let mut s = String::new();
            let mut j = i;
            while j < chars.len()
                && (chars[j].is_alphanumeric()
                    || chars[j] == '_'
                    || chars[j] == '°'
                    || chars[j] == 'π')
            {
                s.push(chars[j]);
                j += 1;
            }
            out.push(Tok::Ident(s.to_lowercase()));
            i = j;
            continue;
        }
        let tok = match c {
            '+' | '-' | '/' | '^' | '%' => Tok::Op(c),
            '−' => Tok::Op('-'),
            '*' | '×' | '·' => {
                if c == '*' && chars.get(i + 1) == Some(&'*') {
                    i += 1;
                    Tok::Op('^')
                } else {
                    Tok::Op('*')
                }
            }
            '÷' => Tok::Op('/'),
            '(' => {
                depth += 1;
                Tok::LParen
            }
            ')' => {
                depth = depth.saturating_sub(1);
                Tok::RParen
            }
            ';' => Tok::Sep,
            ',' if locale == Locale::En || chars.get(i + 1).is_none_or(|n| !n.is_ascii_digit()) => {
                Tok::Sep
            }
            _ => return Err(CalcError::Syntax),
        };
        out.push(tok);
        i += 1;
    }
    Ok(out)
}

#[derive(Debug, Clone, Copy)]
struct Val {
    v: f64,
    /// Written as a percentage (`15%`).
    percent: bool,
}

struct Parser {
    toks: Vec<Tok>,
    pos: usize,
    depth: usize,
    /// Something beyond a plain number was used.
    interesting: bool,
}

impl Parser {
    fn peek(&self) -> Option<&Tok> {
        self.toks.get(self.pos)
    }

    fn next(&mut self) -> Option<Tok> {
        let t = self.toks.get(self.pos).cloned();
        self.pos += 1;
        t
    }

    fn enter(&mut self) -> Result<(), CalcError> {
        self.depth += 1;
        if self.depth > MAX_DEPTH {
            Err(CalcError::TooComplex)
        } else {
            Ok(())
        }
    }

    fn sum(&mut self) -> Result<Val, CalcError> {
        self.enter()?;
        let mut left = self.product()?;
        while let Some(Tok::Op(op @ ('+' | '-'))) = self.peek().cloned() {
            self.next();
            self.interesting = true;
            let right = self.product()?;
            let delta = if right.percent {
                left.v * right.v
            } else {
                right.v
            };
            left = Val {
                v: if op == '+' {
                    left.v + delta
                } else {
                    left.v - delta
                },
                percent: false,
            };
        }
        self.depth -= 1;
        Ok(left)
    }

    fn product(&mut self) -> Result<Val, CalcError> {
        let mut left = self.unary()?;
        loop {
            match self.peek().cloned() {
                Some(Tok::Op(op @ ('*' | '/'))) => {
                    self.next();
                    self.interesting = true;
                    let r = self.unary()?;
                    left = Val {
                        v: if op == '*' {
                            left.v * r.v
                        } else {
                            left.v / r.v
                        },
                        percent: false,
                    };
                }
                Some(Tok::Ident(w)) if w == "mod" => {
                    self.next();
                    self.interesting = true;
                    let r = self.unary()?;
                    left = Val {
                        v: left.v.rem_euclid(r.v),
                        percent: false,
                    };
                }
                Some(Tok::Ident(w)) if (w == "of" || w == "von") && left.percent => {
                    self.next();
                    let r = self.unary()?;
                    left = Val {
                        v: left.v * r.v,
                        percent: false,
                    };
                }
                _ => return Ok(left),
            }
        }
    }

    fn unary(&mut self) -> Result<Val, CalcError> {
        self.enter()?;
        let v = match self.peek() {
            Some(Tok::Op('-')) => {
                self.next();
                let inner = self.unary()?;
                Val {
                    v: -inner.v,
                    percent: inner.percent,
                }
            }
            Some(Tok::Op('+')) => {
                self.next();
                self.unary()?
            }
            _ => self.power()?,
        };
        self.depth -= 1;
        Ok(v)
    }

    fn power(&mut self) -> Result<Val, CalcError> {
        let base = self.postfix()?;
        if let Some(Tok::Op('^')) = self.peek() {
            self.next();
            self.interesting = true;
            let exp = self.unary()?;
            return Ok(Val {
                v: base.v.powf(exp.v),
                percent: false,
            });
        }
        Ok(base)
    }

    fn postfix(&mut self) -> Result<Val, CalcError> {
        let mut v = self.primary()?;
        if let Some(Tok::Op('%')) = self.peek() {
            self.next();
            self.interesting = true;
            v = Val {
                v: v.v / 100.0,
                percent: true,
            };
        }
        Ok(v)
    }

    fn primary(&mut self) -> Result<Val, CalcError> {
        match self.next() {
            Some(Tok::Num(n)) => Ok(Val {
                v: n,
                percent: false,
            }),
            Some(Tok::LParen) => {
                let v = self.sum()?;
                match self.next() {
                    Some(Tok::RParen) => Ok(Val {
                        v: v.v,
                        percent: v.percent,
                    }),
                    _ => Err(CalcError::Syntax),
                }
            }
            Some(Tok::Ident(name)) => {
                if let Some(c) = constant(&name) {
                    return Ok(Val {
                        v: c,
                        percent: false,
                    });
                }
                if !matches!(self.peek(), Some(Tok::LParen)) {
                    // `sqrt 2`: a function of one argument without parentheses.
                    if !UNARY_FUNCTIONS.contains(&name.as_str()) || self.peek().is_none() {
                        return Err(CalcError::Syntax);
                    }
                    let arg = self.unary()?;
                    self.interesting = true;
                    return Ok(Val {
                        v: function(&name, &[arg.v])?,
                        percent: false,
                    });
                }
                self.next();
                let mut args = Vec::new();
                if !matches!(self.peek(), Some(Tok::RParen)) {
                    loop {
                        args.push(self.sum()?.v);
                        match self.next() {
                            Some(Tok::Sep) => continue,
                            Some(Tok::RParen) => break,
                            _ => return Err(CalcError::Syntax),
                        }
                    }
                } else {
                    self.next();
                }
                self.interesting = true;
                Ok(Val {
                    v: function(&name, &args)?,
                    percent: false,
                })
            }
            _ => Err(CalcError::Syntax),
        }
    }
}

fn constant(name: &str) -> Option<f64> {
    match name {
        "pi" | "π" => Some(std::f64::consts::PI),
        "e" => Some(std::f64::consts::E),
        "tau" => Some(std::f64::consts::TAU),
        _ => None,
    }
}

/// Functions of one argument (they also work without parentheses).
const UNARY_FUNCTIONS: &[&str] = &[
    "sqrt", "wurzel", "cbrt", "abs", "sin", "cos", "tan", "asin", "acos", "atan", "ln", "log",
    "log10", "log2", "exp", "floor", "ceil", "round",
];

fn function(name: &str, args: &[f64]) -> Result<f64, CalcError> {
    let one = |f: fn(f64) -> f64| match args {
        [x] => Ok(f(*x)),
        _ => Err(CalcError::Syntax),
    };
    match name {
        "sqrt" | "wurzel" => one(f64::sqrt),
        "cbrt" => one(f64::cbrt),
        "abs" => one(f64::abs),
        "sin" => one(f64::sin),
        "cos" => one(f64::cos),
        "tan" => one(f64::tan),
        "asin" => one(f64::asin),
        "acos" => one(f64::acos),
        "atan" => one(f64::atan),
        "ln" => one(f64::ln),
        "log" | "log10" => one(f64::log10),
        "log2" => one(f64::log2),
        "exp" => one(f64::exp),
        "floor" => one(f64::floor),
        "ceil" => one(f64::ceil),
        "round" => match args {
            [x] => Ok(x.round()),
            [x, digits] if digits.fract() == 0.0 && (0.0..=15.0).contains(digits) => {
                #[allow(clippy::cast_possible_truncation)]
                let f = 10f64.powi(*digits as i32);
                Ok((x * f).round() / f)
            }
            _ => Err(CalcError::Syntax),
        },
        "min" if !args.is_empty() => Ok(args.iter().copied().fold(f64::INFINITY, f64::min)),
        "max" if !args.is_empty() => Ok(args.iter().copied().fold(f64::NEG_INFINITY, f64::max)),
        _ => Err(CalcError::Syntax),
    }
}

/// Evaluates an expression.
pub fn evaluate(input: &str, locale: Locale) -> Result<f64, CalcError> {
    evaluate_with_info(input, locale).map(|(v, _, _)| v)
}

/// Evaluates and reports whether anything beyond a plain number was used.
pub(super) fn evaluate_with_info(
    input: &str,
    locale: Locale,
) -> Result<(f64, String, bool), CalcError> {
    let toks = tokenize(input, locale)?;
    if toks.is_empty() {
        return Err(CalcError::Syntax);
    }
    let hex_literal = input.to_lowercase().contains("0x") || input.to_lowercase().contains("0b");
    let mut p = Parser {
        toks,
        pos: 0,
        depth: 0,
        interesting: false,
    };
    let v = p.sum()?;
    if p.pos != p.toks.len() {
        return Err(CalcError::Syntax);
    }
    // A percentage alone ("50%") is a value too.
    let value = v.v;
    if !value.is_finite() {
        return Err(CalcError::NotFinite);
    }
    Ok((value, input.trim().to_owned(), p.interesting || hex_literal))
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    #[test]
    fn tokens() {
        assert_eq!(tokenize("1,5", Locale::De).unwrap(), vec![Tok::Num(1.5)]);
        assert_eq!(
            tokenize("1,5", Locale::En).unwrap(),
            vec![Tok::Num(1.0), Tok::Sep, Tok::Num(5.0)]
        );
        assert_eq!(
            tokenize("2**3", Locale::En).unwrap(),
            vec![Tok::Num(2.0), Tok::Op('^'), Tok::Num(3.0)]
        );
        assert_eq!(tokenize("3×4÷2", Locale::En).unwrap().len(), 5);
        assert!(tokenize("2 & 3", Locale::En).is_err());
    }

    #[test]
    fn decimal_marks_and_thousands() {
        let num = |s: &str, l| match tokenize(s, l).unwrap().as_slice() {
            [Tok::Num(n)] => *n,
            other => panic!("{s}: {other:?}"),
        };
        assert_eq!(num("1.000", Locale::De), 1000.0);
        assert_eq!(num("1.000.000", Locale::De), 1_000_000.0);
        assert_eq!(num("1.000,5", Locale::De), 1000.5);
        assert_eq!(num("1.5", Locale::De), 1.5);
        assert_eq!(num("1.2345", Locale::De), 1.2345);
        assert_eq!(num("1,000", Locale::En), 1000.0);
        assert_eq!(num("12,345.5", Locale::En), 12345.5);
        // No thousands after a leading zero or more than three digits.
        assert_eq!(num("0.125", Locale::De), 0.125);
        assert_eq!(num("1234.567", Locale::De), 1234.567);
        assert_eq!(evaluate("0.125 * 8", Locale::De), Ok(1.0));
        assert!(
            evaluate("0,125 * 8", Locale::En).is_err(),
            "not 125 in English"
        );
        // Arguments stay apart inside parentheses.
        assert_eq!(evaluate("max(1,000)", Locale::En), Ok(1.0));
        // Dates and addresses are no numbers.
        assert!(evaluate("15.10.2026", Locale::De).is_err());
        assert!(evaluate("192.168.1.1", Locale::En).is_err());
    }

    #[test]
    fn functions_without_parentheses() {
        assert!((evaluate("sqrt 2", Locale::En).unwrap() - 2f64.sqrt()).abs() < 1e-12);
        assert_eq!(evaluate("sqrt 16 + 1", Locale::En), Ok(5.0));
        assert_eq!(evaluate("abs -3", Locale::En), Ok(3.0));
        // A function name alone or with words is no calculation.
        assert!(evaluate("log", Locale::En).is_err());
        assert!(evaluate("log viewer", Locale::En).is_err());
        assert!(evaluate("max 2", Locale::En).is_err());
    }

    #[test]
    fn depth_is_limited() {
        let deep = format!("{}1{}", "(".repeat(200), ")".repeat(200));
        assert_eq!(evaluate(&deep, Locale::En), Err(CalcError::TooComplex));
        let unary = format!("{}1", "-".repeat(500));
        assert!(evaluate(&unary, Locale::En).is_err());
    }

    proptest! {
        #[test]
        fn never_panics(s in "\\PC{0,80}") {
            let _ = evaluate(&s, Locale::En);
            let _ = evaluate(&s, Locale::De);
        }

        #[test]
        fn integer_arithmetic_is_exact(a in -10_000i64..10_000, b in -10_000i64..10_000) {
            #[allow(clippy::cast_precision_loss)]
            let expected = (a + b) as f64;
            prop_assert_eq!(evaluate(&format!("{a} + {b}"), Locale::En).unwrap(), expected);
        }
    }
}
