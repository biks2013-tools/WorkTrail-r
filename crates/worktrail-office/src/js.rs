//! JavaScript's ways with text and numbers, where upstream's writers depend on them: lengths and cuts in UTF-16
//! units, its white space, how a number is written, how a half is rounded.

pub const JS_S: &str = r"[\t\n\x0B\x0C\r \u{a0}\u{1680}\u{2000}-\u{200a}\u{2028}\u{2029}\u{202f}\u{205f}\u{3000}\u{feff}]";

/// Any character but a line end, as JavaScript's `.` (the `regex` library's `.` leaves out only `\n`).
pub const JS_DOT: &str = r"[^\n\r\u{2028}\u{2029}]";

/// A pattern compiled once. `{S}` is JavaScript's `\s`, `{.}` its `.`; `\d` must be written `[0-9]`, `\w`
/// `[A-Za-z0-9_]` and `\b` `(?-u:\b)`, as upstream's patterns (without the `u` flag) mean them.
macro_rules! jre {
    ($pattern:expr) => {{
        static RE: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
        RE.get_or_init(|| regex::Regex::new(&$pattern.replace("{S}", $crate::js::JS_S).replace("{.}", $crate::js::JS_DOT)).expect("the pattern is valid"))
    }};
}
pub(crate) use jre;

pub fn is_space(c: char) -> bool {
    matches!(c, '\t' | '\n' | '\u{b}' | '\u{c}' | '\r' | ' ' | '\u{a0}' | '\u{1680}' | '\u{2000}'..='\u{200a}' | '\u{2028}' | '\u{2029}' | '\u{202f}' | '\u{205f}' | '\u{3000}' | '\u{feff}')
}

pub fn trim(text: &str) -> &str {
    text.trim_matches(is_space)
}

pub fn trim_start(text: &str) -> &str {
    text.trim_start_matches(is_space)
}

pub fn is_word(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

pub fn len16(text: &str) -> usize {
    text.chars().map(char::len_utf16).sum()
}

/// `text.slice(from, to)` in UTF-16 units; half of a pair becomes U+FFFD (the bytes upstream writes for it).
pub fn slice16(text: &str, from: usize, to: usize) -> String {
    let units: Vec<u16> = text.encode_utf16().collect();
    let to = to.min(units.len());
    if from >= to {
        return String::new();
    }
    String::from_utf16_lossy(&units[from..to])
}

/// `Math.round`: a half goes up (towards +∞), where Rust's `round` goes away from zero.
pub fn round(x: f64) -> f64 {
    (x + 0.5).floor()
}

/// `Math.max` of two: not a number when either is not.
pub fn max(a: f64, b: f64) -> f64 {
    if a.is_nan() || b.is_nan() { f64::NAN } else { a.max(b) }
}

/// A number as JavaScript writes it (`String(x)`): "5" for 5.0, "1e+21", "1e-7", "0" for -0.
pub fn number(x: f64) -> String {
    if x.is_nan() {
        return "NaN".to_string();
    }
    if x.is_infinite() {
        return if x > 0.0 { "Infinity" } else { "-Infinity" }.to_string();
    }
    if x == 0.0 {
        return "0".to_string();
    }
    let written = format!("{:e}", x.abs());
    let (mantissa, exponent) = written.split_once('e').expect("an exponent");
    let digits: String = mantissa.chars().filter(char::is_ascii_digit).collect();
    let exponent: i32 = exponent.parse().expect("a whole exponent");
    let (k, n) = (digits.len() as i32, exponent + 1);
    let body = if k <= n && n <= 21 {
        format!("{digits}{}", "0".repeat((n - k) as usize))
    } else if 0 < n && n <= 21 {
        format!("{}.{}", &digits[..n as usize], &digits[n as usize..])
    } else if -6 < n && n <= 0 {
        format!("0.{}{digits}", "0".repeat((-n) as usize))
    } else {
        let sign = if n - 1 < 0 { '-' } else { '+' };
        let rest = if k == 1 { String::new() } else { format!(".{}", &digits[1..]) };
        format!("{}{rest}e{sign}{}", &digits[..1], (n - 1).abs())
    };
    if x < 0.0 { format!("-{body}") } else { body }
}

/// `Number(text)` for what a size in an SVG can be: a decimal number, "" as 0, anything else not a number.
pub fn to_number(text: &str) -> f64 {
    let text = trim(text);
    if text.is_empty() {
        return 0.0;
    }
    if !text.chars().all(|c| c.is_ascii_digit() || matches!(c, '.' | 'e' | 'E' | '+' | '-')) || text.ends_with(['e', 'E']) {
        return f64::NAN;
    }
    text.parse().unwrap_or(f64::NAN)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_are_written_as_javascript_writes_them() {
        // Taken from node: [5, 5.5, -0, 1e21, 1e-7, 123456789012345680000, 0.000001, 1.5e-7, -2.5, 2**53 + 2, 1e20, 0.1 + 0.2, 100, 1.25e25].map(String)
        let cases: [(f64, &str); 14] = [
            (5.0, "5"), (5.5, "5.5"), (-0.0, "0"), (1e21, "1e+21"), (1e-7, "1e-7"), (123456789012345680000.0, "123456789012345680000"), (0.000001, "0.000001"),
            (1.5e-7, "1.5e-7"), (-2.5, "-2.5"), (9007199254740994.0, "9007199254740994"), (1e20, "100000000000000000000"), (0.1 + 0.2, "0.30000000000000004"), (100.0, "100"), (1.25e25, "1.25e+25"),
        ];
        for (x, text) in cases {
            assert_eq!(number(x), text);
        }
        assert_eq!((round(2.5), round(-2.5), round(-2.6), round(0.49999)), (3.0, -2.0, -3.0, 0.0));
        assert!(max(1.0, f64::NAN).is_nan());
        assert_eq!((slice16("a😀b", 0, 2), len16("a😀b")), ("a\u{fffd}".to_string(), 4));
    }
}
