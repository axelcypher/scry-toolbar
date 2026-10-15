//! Calculator: arithmetic, functions, percentages, number bases and unit conversion.
//!
//! ```text
//! 2 * (3 + 4)        → 14
//! sqrt(2) ^ 2        → 2
//! 15% of 80          → 12           80 + 15%  → 92
//! 0xff + 0b101       → 260          255 in hex → 0xFF
//! 10 km in mi        → 6.2137 mi    20 °C to F → 68 °F
//! sqrt 2             → 1.4142135624 (functions of one argument without parentheses)
//! 1,5 * 2            → 3            (German decimal comma; 1.5 and 1.000 work as well)
//! ```
//!
//! The parser is a small recursive-descent parser over `f64`; it never panics and rejects
//! inputs it does not understand, so ordinary search words do not produce results.

mod eval;
mod units;

pub use eval::{CalcError, evaluate};
pub use units::{Conversion, convert};

/// What the calculator understood in a query.
#[derive(Debug, Clone, PartialEq)]
pub enum Answer {
    /// A number, with the expression in a normalised form.
    Number { value: f64, expression: String },
    /// A value in another base, e.g. `255 in hex`.
    Base { value: i128, text: String },
    /// A unit conversion.
    Conversion(Conversion),
}

/// Decimal separator for parsing and formatting.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Locale {
    /// `1.5`, thousands `1,000`.
    En,
    /// `1,5`, thousands `1.000`.
    De,
}

/// Interprets `input`, or returns `None` if it is not something to calculate.
///
/// A bare number is not an answer (it would show up for every number typed into the launcher);
/// it needs an operator, a function, a unit conversion or a base conversion.
pub fn answer(input: &str, locale: Locale) -> Option<Answer> {
    let input = input.trim().trim_start_matches('=').trim();
    if input.is_empty() || input.len() > 512 {
        return None;
    }
    if let Some(c) = units::parse_conversion(input, locale) {
        return Some(Answer::Conversion(c));
    }
    if let Some(b) = base_conversion(input, locale) {
        return Some(b);
    }
    let (value, expression, interesting) = eval::evaluate_with_info(input, locale).ok()?;
    interesting.then_some(Answer::Number { value, expression })
}

/// `<expr> in hex|bin|oct|dec`.
fn base_conversion(input: &str, locale: Locale) -> Option<Answer> {
    let lower = input.to_lowercase();
    let (expr, target) = ["in", "to", "as", "->", "="].iter().find_map(|sep| {
        lower
            .rsplit_once(&format!(" {sep} "))
            .map(|(a, b)| (a.to_owned(), b.trim().to_owned()))
    })?;
    let radix = match target.as_str() {
        "hex" | "hexadecimal" => 16,
        "bin" | "binary" | "binär" => 2,
        "oct" | "octal" | "oktal" => 8,
        "dec" | "decimal" | "dezimal" => 10,
        _ => return None,
    };
    let value = eval::evaluate(&expr, locale).ok()?;
    if !value.is_finite() || value.fract() != 0.0 || value.abs() > 2f64.powi(100) {
        return None;
    }
    #[allow(clippy::cast_possible_truncation)]
    let int = value as i128;
    let text = match radix {
        16 => format!(
            "{}0x{:X}",
            if int < 0 { "-" } else { "" },
            int.unsigned_abs()
        ),
        2 => format!(
            "{}0b{:b}",
            if int < 0 { "-" } else { "" },
            int.unsigned_abs()
        ),
        8 => format!(
            "{}0o{:o}",
            if int < 0 { "-" } else { "" },
            int.unsigned_abs()
        ),
        _ => int.to_string(),
    };
    Some(Answer::Base { value: int, text })
}

/// Decimals that keep 12 significant digits (at most 10), hiding binary floating-point noise
/// such as 0.1 + 0.2 = 0.30000000000000004.
fn decimals(value: f64) -> usize {
    let abs = value.abs();
    if abs == 0.0 || !abs.is_finite() {
        return 0;
    }
    #[allow(clippy::cast_possible_truncation)]
    let int_digits = abs.log10().floor() as i32 + 1;
    usize::try_from((12 - int_digits).clamp(0, 10)).unwrap_or(0)
}

/// Removes trailing zeros of a fraction ("1.500" → "1.5", "2.000" → "2").
fn trim_fraction(s: &str) -> &str {
    if s.contains('.') {
        s.trim_end_matches('0').trim_end_matches('.')
    } else {
        s
    }
}

/// Decimals for measured values (unit conversions): four, or four significant digits for values
/// below one (at most 10).
pub fn measure_decimals(value: f64) -> usize {
    let abs = value.abs();
    if abs >= 1.0 || abs == 0.0 || !abs.is_finite() {
        return 4;
    }
    #[allow(clippy::cast_possible_truncation)]
    let leading_zeros = -(abs.log10().floor() as i32) - 1;
    usize::try_from((leading_zeros + 4).clamp(4, 10)).unwrap_or(4)
}

/// Formats a number for display: up to 10 significant decimals, trailing zeros removed,
/// thousands separators, scientific notation for very large or small values.
pub fn format_number(value: f64, locale: Locale) -> String {
    format_number_to(value, locale, decimals(value))
}

/// [`format_number`] with at most `max_decimals` decimals.
pub fn format_number_to(value: f64, locale: Locale, max_decimals: usize) -> String {
    if value.is_nan() {
        return "NaN".to_owned();
    }
    if value.is_infinite() {
        return if value > 0.0 {
            "∞".to_owned()
        } else {
            "-∞".to_owned()
        };
    }
    let abs = value.abs();
    if abs != 0.0 && !(1e-6..1e15).contains(&abs) {
        let s = format!("{value:.6e}");
        // 1.230000e5 → 1.23e5
        let (mantissa, exp) = s.split_once('e').unwrap_or((&s, "0"));
        let mantissa = mantissa.trim_end_matches('0').trim_end_matches('.');
        let out = format!("{mantissa}e{exp}");
        return if locale == Locale::De {
            out.replace('.', ",")
        } else {
            out
        };
    }
    let rounded = format!("{value:.*}", decimals(value).min(max_decimals));
    let rounded = trim_fraction(&rounded);
    let rounded = if rounded == "-0" { "0" } else { rounded };
    let (int_part, frac) = match rounded.split_once('.') {
        Some((i, f)) => (i, Some(f)),
        None => (rounded, None),
    };
    let (sign, digits) = int_part
        .strip_prefix('-')
        .map_or(("", int_part), |d| ("-", d));
    let (thousands, decimal) = match locale {
        Locale::En => (',', '.'),
        Locale::De => ('.', ','),
    };
    let mut grouped = String::new();
    for (i, ch) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 {
            grouped.push(thousands);
        }
        grouped.push(ch);
    }
    match frac {
        Some(f) => format!("{sign}{grouped}{decimal}{f}"),
        None => format!("{sign}{grouped}"),
    }
}

/// The plain value for copying (no thousands separators, `.` or `,` as decimal mark).
pub fn plain_number(value: f64, locale: Locale) -> String {
    plain_number_to(value, locale, decimals(value))
}

/// [`plain_number`] with at most `max_decimals` decimals.
pub fn plain_number_to(value: f64, locale: Locale, max_decimals: usize) -> String {
    let s = format!("{value:.*}", decimals(value).min(max_decimals));
    let s = trim_fraction(&s);
    let s = if s == "-0" { "0" } else { s };
    if locale == Locale::De {
        s.replace('.', ",")
    } else {
        s.to_owned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn num(input: &str) -> f64 {
        match answer(input, Locale::En) {
            Some(Answer::Number { value, .. }) => value,
            other => panic!("{input}: {other:?}"),
        }
    }

    #[test]
    fn arithmetic_and_functions() {
        assert_eq!(num("2 * (3 + 4)"), 14.0);
        assert_eq!(num("=2+2"), 4.0);
        assert!((num("sqrt(2) ^ 2") - 2.0).abs() < 1e-12);
        assert_eq!(num("2^3^2"), 512.0, "power is right-associative");
        assert_eq!(num("-2^2"), -4.0);
        assert_eq!(num("10 / 4"), 2.5);
        assert_eq!(num("7 mod 3"), 1.0);
        assert!((num("sin(pi/2)") - 1.0).abs() < 1e-12);
        assert_eq!(num("max(1, 5, 3)"), 5.0);
        assert_eq!(num("round(2.567, 2)"), 2.57);
        assert_eq!(num("1e3 + 1"), 1001.0);
        assert_eq!(num("1_000 * 2"), 2000.0);
    }

    #[test]
    fn percentages() {
        assert_eq!(num("15% of 80"), 12.0);
        assert_eq!(num("80 + 15%"), 92.0);
        assert_eq!(num("80 - 25%"), 60.0);
        assert_eq!(num("50%"), 0.5);
    }

    #[test]
    fn bases() {
        assert_eq!(num("0xff + 0b101"), 260.0);
        assert_eq!(
            answer("255 in hex", Locale::En),
            Some(Answer::Base {
                value: 255,
                text: "0xFF".into()
            })
        );
        assert_eq!(
            answer("10 to bin", Locale::En),
            Some(Answer::Base {
                value: 10,
                text: "0b1010".into()
            })
        );
        assert_eq!(
            answer("0x1F in dec", Locale::En),
            Some(Answer::Base {
                value: 31,
                text: "31".into()
            })
        );
        assert_eq!(answer("1.5 in hex", Locale::En), None);
    }

    #[test]
    fn german_decimal_comma() {
        match answer("1,5 * 2", Locale::De) {
            Some(Answer::Number { value, .. }) => assert_eq!(value, 3.0),
            other => panic!("{other:?}"),
        }
        // In German, function arguments are separated by ';' or ', ' (comma and space).
        match answer("max(1,5; 2)", Locale::De) {
            Some(Answer::Number { value, .. }) => assert_eq!(value, 2.0),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn plain_words_and_numbers_are_not_answers() {
        for q in [
            "docker",
            "proxmox web",
            "42",
            "-7",
            "1.5",
            "e",
            "pi",
            "",
            "(",
            "2 +",
            "web-01",
            "vm 100",
        ] {
            assert!(answer(q, Locale::En).is_none(), "{q:?}");
        }
    }

    #[test]
    fn errors_are_rejections_not_panics() {
        for q in [
            "1/0",
            "sqrt(-1)",
            "((((((1",
            "9^9^9^9",
            "foo(2)",
            "2 ** 3 **",
        ] {
            let _ = answer(q, Locale::En);
        }
        assert!(answer(&"1+".repeat(400), Locale::En).is_none());
    }

    #[test]
    fn formatting() {
        assert_eq!(format_number(1234567.891, Locale::En), "1,234,567.891");
        assert_eq!(format_number(1234567.891, Locale::De), "1.234.567,891");
        assert_eq!(format_number(0.1 + 0.2, Locale::En), "0.3");
        assert_eq!(format_number(-0.0, Locale::En), "0");
        assert_eq!(format_number(1e20, Locale::En), "1e20");
        assert_eq!(format_number(1.5e-9, Locale::De), "1,5e-9");
        assert_eq!(format_number(f64::INFINITY, Locale::En), "∞");
        assert_eq!(plain_number(1234.5, Locale::De), "1234,5");
    }
}
