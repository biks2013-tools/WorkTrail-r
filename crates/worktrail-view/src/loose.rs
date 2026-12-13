//! How Foundation reads and writes loose JSON (`JSONSerialization`, `as?` casts, `NSNumber`,
//! `ISO8601DateFormatter`), for the ports that read the agent's lines with `[String: Any]`.
//!
//! Not a port of one Swift file: the rules here were checked against Foundation on macOS
//! (a probe built from `JSONSerialization` and `ISO8601DateFormatter`).

use std::cmp::Ordering;

use jiff::Timestamp;
use serde_json::{Map, Value};

/// A JSON object, as `[String: Any]`.
pub type Object = Map<String, Value>;

/// `JSONSerialization.jsonObject(with:) as? [String: Any]`: a line that is JSON with an object at the top.
pub fn object(line: &str) -> Option<Object> {
    match serde_json::from_str::<Value>(line) {
        Ok(Value::Object(map)) => Some(map),
        _ => None,
    }
}

/// `value as? String`.
pub fn string(value: Option<&Value>) -> Option<&str> {
    value.and_then(Value::as_str)
}

/// `value as? Bool`: a JSON boolean, or a number that is exactly 0 or 1 (an `NSNumber` bridges to `Bool` then).
pub fn bool(value: Option<&Value>) -> Option<bool> {
    match value? {
        Value::Bool(b) => Some(*b),
        Value::Number(n) => match n.as_f64() {
            Some(0.0) => Some(false),
            Some(1.0) => Some(true),
            _ => None,
        },
        _ => None,
    }
}

/// `(value as? NSNumber)?.intValue`: a number, cut toward zero; a boolean is 1 or 0.
pub fn int(value: Option<&Value>) -> Option<i64> {
    match value? {
        Value::Bool(b) => Some(i64::from(*b)),
        Value::Number(n) => {
            if let Some(i) = n.as_i64() {
                Some(i)
            } else if let Some(u) = n.as_u64() {
                Some(u as i64)
            } else {
                n.as_f64().map(|x| x.trunc() as i64)
            }
        }
        _ => None,
    }
}

/// `(value as? NSNumber)?.doubleValue`.
pub fn double(value: Option<&Value>) -> Option<f64> {
    match value? {
        Value::Bool(b) => Some(if *b { 1.0 } else { 0.0 }),
        Value::Number(n) => n.as_f64(),
        _ => None,
    }
}

/// `value as? [String: Any]`.
pub fn dict(value: Option<&Value>) -> Option<&Object> {
    value.and_then(Value::as_object)
}

/// `value as? [[String: Any]]`: all or nothing; one element that is not an object makes the whole cast fail.
pub fn dicts(value: Option<&Value>) -> Option<Vec<&Object>> {
    value?.as_array()?.iter().map(Value::as_object).collect()
}

/// `value as? [String]`: all or nothing.
pub fn strings(value: Option<&Value>) -> Option<Vec<&str>> {
    value?.as_array()?.iter().map(Value::as_str).collect()
}

/// `ISO8601DateFormatter` with `.withInternetDateTime` and, when `fractional`, `.withFractionalSeconds`.
/// With fractions the formatter takes only a time that has them; without, only one that has none.
/// The time is kept to the millisecond, as Foundation keeps it.
pub fn iso_date(text: &str, fractional: bool) -> Option<Timestamp> {
    let bytes = text.as_bytes();
    let digits = |range: std::ops::Range<usize>| {
        bytes
            .get(range)
            .is_some_and(|part| part.iter().all(u8::is_ascii_digit))
    };
    let at = |index: usize, byte: u8| bytes.get(index) == Some(&byte);
    if !(digits(0..4)
        && at(4, b'-')
        && digits(5..7)
        && at(7, b'-')
        && digits(8..10)
        && at(10, b'T')
        && digits(11..13)
        && at(13, b':')
        && digits(14..16)
        && at(16, b':')
        && digits(17..19))
    {
        return None;
    }
    let mut index = 19;
    let mut fraction = "";
    if at(index, b'.') {
        let start = index + 1;
        let mut end = start;
        while bytes.get(end).is_some_and(u8::is_ascii_digit) {
            end += 1;
        }
        if end == start {
            return None;
        }
        fraction = &text[start..end];
        index = end;
    }
    if fractional == fraction.is_empty() {
        return None;
    }
    let zone = &text[index..];
    let offset = if zone == "Z" {
        "Z".to_string()
    } else {
        let zb = zone.as_bytes();
        let sign_ok = matches!(zb.first(), Some(b'+') | Some(b'-'));
        let all_digits = |part: &[u8]| part.iter().all(u8::is_ascii_digit);
        if sign_ok
            && zb.len() == 6
            && zb[3] == b':'
            && all_digits(&zb[1..3])
            && all_digits(&zb[4..6])
        {
            zone.to_string()
        } else if sign_ok && zb.len() == 5 && all_digits(&zb[1..5]) {
            format!("{}:{}", &zone[..3], &zone[3..])
        } else {
            return None;
        }
    };
    let millis: String = fraction.chars().take(3).collect();
    let millis = if millis.is_empty() {
        String::new()
    } else {
        format!(".{millis}")
    };
    format!("{}{}{}", &text[..19], millis, offset)
        .parse::<Timestamp>()
        .ok()
}

/// `JSONSerialization.data(withJSONObject:options: [.prettyPrinted, .sortedKeys, .withoutEscapingSlashes])`
/// as text; nil (here `None`) when the value is not an object or an array, as `isValidJSONObject` says.
pub fn pretty_sorted(value: &Value) -> Option<String> {
    if !(value.is_object() || value.is_array()) {
        return None;
    }
    let mut out = String::new();
    write_value(value, 0, &mut out);
    Some(out)
}

fn write_value(value: &Value, depth: usize, out: &mut String) {
    let indent = |depth: usize| "  ".repeat(depth);
    match value {
        Value::Null => out.push_str("null"),
        Value::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
        Value::Number(n) => {
            if let Some(i) = n.as_i64() {
                out.push_str(&i.to_string());
            } else if let Some(u) = n.as_u64() {
                out.push_str(&u.to_string());
            } else if let Some(x) = n.as_f64() {
                out.push_str(&g17(x));
            }
        }
        Value::String(s) => write_string(s, out),
        Value::Array(items) => {
            out.push_str("[\n");
            if items.is_empty() {
                out.push('\n');
            }
            for (index, item) in items.iter().enumerate() {
                out.push_str(&indent(depth + 1));
                write_value(item, depth + 1, out);
                if index + 1 < items.len() {
                    out.push(',');
                }
                out.push('\n');
            }
            out.push_str(&indent(depth));
            out.push(']');
        }
        Value::Object(map) => {
            out.push_str("{\n");
            if map.is_empty() {
                out.push('\n');
            }
            let mut keys: Vec<&String> = map.keys().collect();
            keys.sort_by(|a, b| collate(a, b));
            for (index, key) in keys.iter().enumerate() {
                out.push_str(&indent(depth + 1));
                write_string(key, out);
                out.push_str(" : ");
                write_value(&map[key.as_str()], depth + 1, out);
                if index + 1 < keys.len() {
                    out.push(',');
                }
                out.push('\n');
            }
            out.push_str(&indent(depth));
            out.push('}');
        }
    }
}

fn write_string(text: &str, out: &mut String) {
    out.push('"');
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\u{8}' => out.push_str("\\b"),
            '\u{c}' => out.push_str("\\f"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
}

/// A double as `printf("%.17g")` writes it, which is how `JSONSerialization` writes one.
pub fn g17(x: f64) -> String {
    if x.is_nan() || x.is_infinite() {
        return String::new();
    }
    if x == 0.0 {
        return if x.is_sign_negative() {
            "-0".to_string()
        } else {
            "0".to_string()
        };
    }
    // 17 significant digits: one before the point and 16 after, in exponent form.
    let scientific = format!("{x:.16e}");
    let (mantissa, exponent) = scientific.split_once('e').unwrap_or((&scientific, "0"));
    let exponent: i32 = exponent.parse().unwrap_or(0);
    let strip = |text: String| -> String {
        if text.contains('.') {
            text.trim_end_matches('0').trim_end_matches('.').to_string()
        } else {
            text
        }
    };
    if !(-4..17).contains(&exponent) {
        let mantissa = strip(mantissa.to_string());
        let sign = if exponent < 0 { '-' } else { '+' };
        format!("{mantissa}e{sign}{:02}", exponent.abs())
    } else {
        let decimals = (16 - exponent).max(0) as usize;
        strip(format!("{x:.decimals$}"))
    }
}

/// The order of `.sortedKeys`. Foundation sorts by the locale's collation, which cannot be had without ICU;
/// this comes near it (checked against Foundation for ASCII keys): white space and punctuation first, in the
/// collation's order of the ASCII ones (` _-,;:!?.'"()[]{}@*/\&#%`^+<=>|~$`), then digits, then letters;
/// runs of digits by their value ("a2" before "a10"; "a1" before "a01"); letters without regard to case, lower
/// case first when that is all that differs; then the shorter; then the bytes.
/// Accented and full-width letters are not folded to their base letter (Foundation puts "ä" with "a" and "ｂ"
/// with "b"; this puts them after "z").
pub fn collate(a: &str, b: &str) -> Ordering {
    primary(a, b)
        .then_with(|| case_order(a, b))
        .then_with(|| a.len().cmp(&b.len()))
        .then_with(|| a.cmp(b))
}

const PUNCTUATION: &str = " _-,;:!?.'\"()[]{}@*/\\&#%`^+<=>|~$";

/// Where a character stands before its own letters: (group, rank in the group).
fn class(c: char) -> (u8, u32) {
    if let Some(index) = PUNCTUATION.find(c) {
        (0, index as u32)
    } else if c.is_numeric() {
        (2, 0)
    } else if c.is_alphabetic() {
        (3, 0)
    } else {
        (1, c as u32)
    }
}

fn primary(a: &str, b: &str) -> Ordering {
    let (mut x, mut y) = (a.chars().peekable(), b.chars().peekable());
    loop {
        match (x.peek().copied(), y.peek().copied()) {
            (None, None) => return Ordering::Equal,
            (None, Some(_)) => return Ordering::Less,
            (Some(_), None) => return Ordering::Greater,
            (Some(c), Some(d)) => {
                if c.is_ascii_digit() && d.is_ascii_digit() {
                    let run = |it: &mut std::iter::Peekable<std::str::Chars>| {
                        let mut digits = String::new();
                        while let Some(c) = it.peek().copied().filter(char::is_ascii_digit) {
                            digits.push(c);
                            it.next();
                        }
                        digits.trim_start_matches('0').to_string()
                    };
                    let (m, n) = (run(&mut x), run(&mut y));
                    let order = m.len().cmp(&n.len()).then_with(|| m.cmp(&n));
                    if order != Ordering::Equal {
                        return order;
                    }
                    continue;
                }
                let order = class(c).cmp(&class(d)).then_with(|| {
                    let (l, m): (String, String) =
                        (c.to_lowercase().collect(), d.to_lowercase().collect());
                    l.cmp(&m)
                });
                if order != Ordering::Equal {
                    return order;
                }
                x.next();
                y.next();
            }
        }
    }
}

fn case_order(a: &str, b: &str) -> Ordering {
    for (c, d) in a.chars().zip(b.chars()) {
        if c != d {
            match (c.is_lowercase(), d.is_lowercase()) {
                (true, false) => return Ordering::Less,
                (false, true) => return Ordering::Greater,
                _ => {}
            }
        }
    }
    Ordering::Equal
}

#[cfg(test)]
mod tests {
    use super::*;

    // The expected texts are what Foundation printed on macOS for the same input.
    #[test]
    fn pretty_json_is_written_as_foundation_writes_it() {
        let value: Value = serde_json::from_str(
            r#"{"b":[1,2.5,1.0,true,null,{},[]],"a":"x/y\"\n\u0001é","B":{"z":1e20,"y":-0.0,"x":0.1}, "_":1}"#,
        )
        .unwrap();
        let expected = "{\n  \"_\" : 1,\n  \"a\" : \"x/y\\\"\\n\\u0001é\",\n  \"b\" : [\n    1,\n    2.5,\n    1,\n    true,\n    null,\n    {\n\n    },\n    [\n\n    ]\n  ],\n  \"B\" : {\n    \"x\" : 0.10000000000000001,\n    \"y\" : -0,\n    \"z\" : 1e+20\n  }\n}";
        assert_eq!(pretty_sorted(&value).unwrap(), expected);
        assert_eq!(pretty_sorted(&Value::String("str".into())), None);
        assert_eq!(pretty_sorted(&serde_json::json!([])).unwrap(), "[\n\n]");
    }

    #[test]
    fn doubles_are_written_with_seventeen_digits() {
        let value: Value = serde_json::from_str(
            "[0.0123, 123456789012345678, 1.5e-7, 0.0001, 12345678901234567890, 3.0e16, 1e17, 100, 1e300, 0.000123]",
        )
        .unwrap();
        let written: Vec<String> = value
            .as_array()
            .unwrap()
            .iter()
            .map(|v| {
                let mut out = String::new();
                write_value(v, 0, &mut out);
                out
            })
            .collect();
        assert_eq!(
            written.join(","),
            "0.0123,123456789012345678,1.4999999999999999e-07,0.0001,12345678901234567890,30000000000000000,1e+17,100,1.0000000000000001e+300,0.00012300000000000001"
        );
    }

    #[test]
    fn keys_are_sorted_near_foundations_order() {
        let sort = |keys: &[&str]| {
            let mut keys: Vec<&str> = keys.to_vec();
            keys.sort_by(|a, b| collate(a, b));
            keys.join(" | ")
        };
        let foundation = [
            "_", "-", "1", "2", "10", "a1", "A1", "a9", "a10", "ab", "aB", "Ab", "b", "B", "e",
            "f", "z", "Z", "σ", "Σ",
        ];
        let mut shuffled = foundation;
        shuffled.reverse();
        assert_eq!(sort(&shuffled), foundation.join(" | "));
        let foundation = [
            "a",
            "a b",
            "a_b",
            "a-b",
            "aa",
            "ab",
            "ac",
            "max",
            "max_results",
            "maxa",
        ];
        let mut shuffled = foundation;
        shuffled.reverse();
        assert_eq!(sort(&shuffled), foundation.join(" | "));
        let punctuation: Vec<String> = PUNCTUATION
            .chars()
            .map(String::from)
            .chain(["0".into(), "a".into()])
            .collect();
        let refs: Vec<&str> = punctuation.iter().map(String::as_str).rev().collect();
        assert_eq!(sort(&refs), punctuation.join(" | "));
        assert_eq!(sort(&["a2", "a001", "a01", "a1"]), "a1 | a01 | a001 | a2");
    }

    #[test]
    fn times_are_read_as_foundations_formatters_read_them() {
        let ms = |t: Option<Timestamp>| t.map(|t| t.as_millisecond());
        assert_eq!(
            ms(iso_date("2026-11-22T17:00:01.500Z", true)),
            Some(1_795_366_801_500)
        );
        assert_eq!(iso_date("2026-11-22T17:00:01.500Z", false), None);
        assert_eq!(iso_date("2026-11-22T17:00:01Z", true), None);
        assert_eq!(
            ms(iso_date("2026-11-22T17:00:01Z", false)),
            Some(1_795_366_801_000)
        );
        assert_eq!(
            ms(iso_date("2026-11-22T17:00:01.5+02:00", true)),
            Some(1_795_359_601_500)
        );
        assert_eq!(
            ms(iso_date("2026-11-22T17:00:01+0200", false)),
            Some(1_795_359_601_000)
        );
        assert_eq!(
            ms(iso_date("2026-11-22T17:00:01.123456789Z", true)),
            Some(1_795_366_801_123)
        );
        for broken in [
            "2026-11-22 17:00:01Z",
            "2026-11-22t17:00:01z",
            "2026-11-22T17:00:01.Z",
            "2026-11-22T17:00Z",
        ] {
            assert_eq!(iso_date(broken, true), None, "{broken}");
            assert_eq!(iso_date(broken, false), None, "{broken}");
        }
    }

    #[test]
    fn casts_are_as_loose_as_foundations() {
        let v: Value =
            serde_json::from_str(r#"{"t":true,"one":1,"two":2,"f":900.7,"onef":1.0,"s":"x"}"#)
                .unwrap();
        assert_eq!(bool(v.get("one")), Some(true));
        assert_eq!(bool(v.get("two")), None);
        assert_eq!(bool(v.get("onef")), Some(true));
        assert_eq!(bool(v.get("s")), None);
        assert_eq!(int(v.get("t")), Some(1));
        assert_eq!(int(v.get("f")), Some(900));
        assert_eq!(int(v.get("s")), None);
        let mixed: Value = serde_json::from_str(r#"[{"a":1}, 2]"#).unwrap();
        assert_eq!(dicts(Some(&mixed)), None);
        let words: Value = serde_json::from_str(r#"["a", 2]"#).unwrap();
        assert_eq!(strings(Some(&words)), None);
        assert_eq!(object("[1]"), None);
        assert_eq!(object("\"text\""), None);
    }
}
