//! Text as upstream's JavaScript treats it: one Unicode form, its idea of white space, and the order of names.

use icu_collator::options::CollatorOptions;
use icu_collator::{Collator, CollatorBorrowed};
use std::cmp::Ordering;
use std::sync::OnceLock;
use unicode_normalization::UnicodeNormalization;

pub fn nfc(text: &str) -> String {
    text.nfc().collect()
}

/// White space as JavaScript's `trim` and `\s` see it.
pub fn is_js_space(c: char) -> bool {
    matches!(c, '\u{9}'..='\u{d}' | ' ' | '\u{a0}' | '\u{1680}' | '\u{2000}'..='\u{200a}' | '\u{2028}' | '\u{2029}' | '\u{202f}' | '\u{205f}' | '\u{3000}' | '\u{feff}')
}

pub fn js_trim(text: &str) -> &str {
    text.trim_matches(is_js_space)
}

/// Port of `norm` (src/store.ts): how two names are compared.
pub fn norm(text: &str) -> String {
    js_trim(&nfc(text).to_lowercase()).to_string()
}

/// The order of names in lists: upstream's `a.localeCompare(b)`, the Unicode collation.
pub fn compare(a: &str, b: &str) -> Ordering {
    static COLLATOR: OnceLock<CollatorBorrowed<'static>> = OnceLock::new();
    COLLATOR
        .get_or_init(|| Collator::try_new(Default::default(), CollatorOptions::default()).expect("the root collation is compiled in"))
        .compare(a, b)
}

/// Port of `safeName` (src/store.ts): a name that is safe as a folder or file name and still readable (Greek
/// stays Greek).
pub fn safe_name(text: &str, max: usize) -> String {
    let replaced: String = nfc(text).chars().map(|c| if matches!(c, '/' | '\\' | ':' | '\u{0}'..='\u{1f}' | '\u{7f}') { '-' } else { c }).collect();
    let mut spaced = String::with_capacity(replaced.len());
    let mut in_space = false;
    for c in replaced.chars() {
        if is_js_space(c) {
            if !in_space {
                spaced.push(' ');
            }
            in_space = true;
        } else {
            spaced.push(c);
            in_space = false;
        }
    }
    let trimmed = js_trim(&spaced);
    let started = trimmed.trim_start_matches(|c: char| c == '.' || c == '_' || c == '-' || is_js_space(c));
    // `slice(0, max)` counts UTF-16 units.
    let mut units = 0;
    let mut cut = String::new();
    for c in started.chars() {
        units += c.len_utf16();
        if units > max {
            break;
        }
        cut.push(c);
    }
    js_trim(&cut).to_string()
}

/// JavaScript's `encodeURI`: everything but letters, digits and `;,/?:@&=+$-_.!~*'()#` as %XX of its UTF-8 bytes.
pub fn encode_uri(text: &str) -> String {
    let mut out = String::new();
    for c in text.chars() {
        if c.is_ascii_alphanumeric() || ";,/?:@&=+$-_.!~*'()#".contains(c) {
            out.push(c);
        } else {
            let mut buffer = [0u8; 4];
            for byte in c.encode_utf8(&mut buffer).bytes() {
                out.push_str(&format!("%{byte:02X}"));
            }
        }
    }
    out
}

/// The order of JavaScript's plain `sort()`: by UTF-16 code units.
pub fn js_sort(items: &mut [String]) {
    items.sort_by(|a, b| a.encode_utf16().cmp(b.encode_utf16()));
}

/// The length of a text as JavaScript counts it (UTF-16 units).
pub fn utf16_len(text: &str) -> usize {
    text.encode_utf16().count()
}

/// JavaScript's `text.slice(from, to)` for positions that are not negative: by UTF-16 units; half of a pair
/// left at an edge becomes U+FFFD.
pub fn utf16_slice(text: &str, from: usize, to: usize) -> String {
    if text.is_ascii() {
        let to = to.min(text.len());
        return text[from.min(to)..to].to_string();
    }
    let units: Vec<u16> = text.encode_utf16().collect();
    let to = to.min(units.len());
    String::from_utf16_lossy(&units[from.min(to)..to])
}

/// White space as JavaScript's `\s`, for a pattern of the `regex` library (whose own `\s` is another set).
pub const JS_S: &str = r"[\t\n\x0B\x0C\r \u{a0}\u{1680}\u{2000}-\u{200a}\u{2028}\u{2029}\u{202f}\u{205f}\u{3000}\u{feff}]";

/// A pattern compiled once. `\s` in it must be written as `{S}` and is JavaScript's; `\d` must be `[0-9]` and
/// `\b` `(?-u:\b)`, as upstream's patterns (without the `u` flag) mean them.
macro_rules! js_re {
    ($pattern:expr) => {{
        static RE: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
        RE.get_or_init(|| regex::Regex::new(&$pattern.replace("{S}", $crate::text::JS_S)).expect("the pattern is valid"))
    }};
}
pub(crate) use js_re;
