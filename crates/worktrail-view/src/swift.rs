//! Swift `String` and Foundation behaviour the ported code depends on, measured against Swift on macOS:
//!
//! - a Swift `Character` is an extended grapheme cluster, so `hasPrefix`, `hasSuffix`, `contains`, `dropFirst`,
//!   `count` and `prefix` work on graphemes (`"e\u{301}".hasPrefix("e")` is false);
//! - `trimmingCharacters(in:)` works on Unicode scalars, with Foundation's own sets (`.whitespaces` holds U+200B
//!   and not `\r`);
//! - `components(separatedBy:)` (NSString) refuses a match that would cut a composed character sequence, but splits
//!   `"\r\n"` at `"\n"`, while `split(separator: "\n")` (Character) does not;
//! - `lowercased()` maps each scalar and has no final-sigma rule (`"ΣΑΣ"` → `"σασ"`);
//! - `Character.isNumber` holds for the CJK ideographs that have a numeric value (`一`).
//!
//! Canonical equivalence (Swift compares `"ό"` and `"ο\u{301}"` as equal) is reproduced only for the Greek
//! letters with tonos and dialytika, which the fixed Greek labels of the email code need; other comparisons are by
//! the bytes of whole graphemes.

use unicode_segmentation::{GraphemeCursor, UnicodeSegmentation};

/// Whether `i` (a byte offset) is between two Characters of `s`.
pub(crate) fn is_boundary(s: &str, i: usize) -> bool {
    if i == 0 || i == s.len() {
        return true;
    }
    if i > s.len() || !s.is_char_boundary(i) {
        return false;
    }
    GraphemeCursor::new(i, s.len(), true)
        .is_boundary(s, 0)
        .unwrap_or(false)
}

/// NSString's idea of a place a search may start or end at: a grapheme boundary, or between `\r` and `\n`.
fn is_ns_boundary(s: &str, i: usize) -> bool {
    is_boundary(s, i) || (i > 0 && i < s.len() && s.as_bytes()[i - 1] == b'\r' && s.as_bytes()[i] == b'\n')
}

/// Whether a text holds a Greek letter with tonos or dialytika, or the combining marks they decompose into.
fn has_greek_marks(s: &str) -> bool {
    s.chars().any(|c| matches!(c, '\u{386}'..='\u{3CE}' | '\u{301}' | '\u{308}'))
}

/// The canonical decomposition of the Greek letters with tonos and dialytika (U+0386–U+03CE), so that the Greek
/// labels match a text written decomposed, as Swift's comparisons do. Other characters stay as they are: this is
/// not full NFD.
fn decompose_greek(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 8);
    for c in s.chars() {
        let parts: &[char] = match c {
            '\u{386}' => &['\u{391}', '\u{301}'],
            '\u{388}' => &['\u{395}', '\u{301}'],
            '\u{389}' => &['\u{397}', '\u{301}'],
            '\u{38A}' => &['\u{399}', '\u{301}'],
            '\u{38C}' => &['\u{39F}', '\u{301}'],
            '\u{38E}' => &['\u{3A5}', '\u{301}'],
            '\u{38F}' => &['\u{3A9}', '\u{301}'],
            '\u{390}' => &['\u{3B9}', '\u{308}', '\u{301}'],
            '\u{3AA}' => &['\u{399}', '\u{308}'],
            '\u{3AB}' => &['\u{3A5}', '\u{308}'],
            '\u{3AC}' => &['\u{3B1}', '\u{301}'],
            '\u{3AD}' => &['\u{3B5}', '\u{301}'],
            '\u{3AE}' => &['\u{3B7}', '\u{301}'],
            '\u{3AF}' => &['\u{3B9}', '\u{301}'],
            '\u{3B0}' => &['\u{3C5}', '\u{308}', '\u{301}'],
            '\u{3CA}' => &['\u{3B9}', '\u{308}'],
            '\u{3CB}' => &['\u{3C5}', '\u{308}'],
            '\u{3CC}' => &['\u{3BF}', '\u{301}'],
            '\u{3CD}' => &['\u{3C5}', '\u{301}'],
            '\u{3CE}' => &['\u{3C9}', '\u{301}'],
            _ => {
                out.push(c);
                continue;
            }
        };
        out.extend(parts);
    }
    out
}

/// Runs `test` on the two texts as they are, and, when they hold Greek marks and differ there, on their
/// decompositions.
fn canonically(s: &str, p: &str, test: fn(&str, &str) -> bool) -> bool {
    if test(s, p) {
        return true;
    }
    if p.is_ascii() || !(has_greek_marks(s) || has_greek_marks(p)) {
        return false;
    }
    test(&decompose_greek(s), &decompose_greek(p))
}

/// Swift `hasPrefix`.
pub(crate) fn has_prefix(s: &str, p: &str) -> bool {
    canonically(s, p, |s, p| p.is_empty() || (s.starts_with(p) && is_boundary(s, p.len())))
}

/// Swift `hasSuffix`.
pub(crate) fn has_suffix(s: &str, p: &str) -> bool {
    canonically(s, p, |s, p| p.is_empty() || (s.ends_with(p) && is_boundary(s, s.len() - p.len())))
}

/// Swift `contains(_: StringProtocol)`: an occurrence made of whole Characters.
pub(crate) fn contains(s: &str, p: &str) -> bool {
    canonically(s, p, contains_exactly)
}

fn contains_exactly(s: &str, p: &str) -> bool {
    if p.is_empty() {
        return true;
    }
    let mut from = 0;
    while let Some(found) = s[from..].find(p) {
        let start = from + found;
        if is_boundary(s, start) && is_boundary(s, start + p.len()) {
            return true;
        }
        from = start + s[start..].chars().next().map_or(1, char::len_utf8);
    }
    false
}

/// Foundation `components(separatedBy:)`: every part, empty ones too.
pub(crate) fn components<'a>(s: &'a str, separator: &str) -> Vec<&'a str> {
    let mut parts = Vec::new();
    let mut part_start = 0;
    let mut from = 0;
    while let Some(found) = s[from..].find(separator) {
        let start = from + found;
        let end = start + separator.len();
        if is_ns_boundary(s, start) && is_ns_boundary(s, end) {
            parts.push(&s[part_start..start]);
            part_start = end;
            from = end;
        } else {
            from = start + s[start..].chars().next().map_or(1, char::len_utf8);
        }
        if from > s.len() {
            break;
        }
    }
    parts.push(&s[part_start..]);
    parts
}

/// Swift `split(separator: Character, omittingEmptySubsequences: false)`.
pub(crate) fn split_keeping_empty<'a>(s: &'a str, separator: &str) -> Vec<&'a str> {
    let mut parts = Vec::new();
    let mut part_start = 0;
    for (at, g) in s.grapheme_indices(true) {
        if g == separator {
            parts.push(&s[part_start..at]);
            part_start = at + g.len();
        }
    }
    parts.push(&s[part_start..]);
    parts
}

/// Swift `dropFirst(n)`.
pub(crate) fn drop_first(s: &str, n: usize) -> &str {
    match s.grapheme_indices(true).nth(n) {
        Some((at, _)) => &s[at..],
        None => "",
    }
}

/// Swift `dropLast()`.
pub(crate) fn drop_last(s: &str) -> &str {
    match s.grapheme_indices(true).next_back() {
        Some((at, _)) => &s[..at],
        None => "",
    }
}

/// Swift `prefix(n)`.
pub(crate) fn prefix(s: &str, n: usize) -> &str {
    match s.grapheme_indices(true).nth(n) {
        Some((at, _)) => &s[..at],
        None => s,
    }
}

/// Swift `first`.
pub(crate) fn first(s: &str) -> Option<&str> {
    s.graphemes(true).next()
}

/// Swift `count`: the number of Characters.
pub(crate) fn count(s: &str) -> usize {
    s.graphemes(true).count()
}

/// Foundation `CharacterSet.whitespaces` (measured on macOS: Zs, tab and U+200B).
pub(crate) fn is_whitespace(c: char) -> bool {
    matches!(
        c,
        '\u{9}' | '\u{20}' | '\u{A0}' | '\u{1680}' | '\u{2000}'..='\u{200B}' | '\u{202F}' | '\u{205F}' | '\u{3000}'
    )
}

/// Foundation `CharacterSet.whitespacesAndNewlines` (the above with U+000A–U+000D, U+0085, U+2028, U+2029).
pub(crate) fn is_whitespace_or_newline(c: char) -> bool {
    is_whitespace(c) || matches!(c, '\u{A}'..='\u{D}' | '\u{85}' | '\u{2028}' | '\u{2029}')
}

/// `trimmingCharacters(in: .whitespaces)`.
pub(crate) fn trim_whitespaces(s: &str) -> &str {
    s.trim_matches(is_whitespace)
}

/// `trimmingCharacters(in: .whitespacesAndNewlines)`.
pub(crate) fn trim_whitespaces_and_newlines(s: &str) -> &str {
    s.trim_matches(is_whitespace_or_newline)
}

/// `trimmingCharacters(in: CharacterSet(charactersIn: set))`.
pub(crate) fn trim_set<'a>(s: &'a str, set: &str) -> &'a str {
    s.trim_matches(|c| set.contains(c))
}

/// Swift `lowercased()`: each scalar on its own, so no final sigma.
pub(crate) fn lowercased(s: &str) -> String {
    s.chars().flat_map(char::to_lowercase).collect()
}

/// Swift `Character.isLetter`: the first scalar is Alphabetic.
pub(crate) fn is_letter(g: &str) -> bool {
    g.chars().next().is_some_and(char::is_alphabetic)
}

/// Swift `Character.isNumber`: the first scalar has a numeric type. Rust's `is_numeric` (Nd, Nl, No) misses the
/// ideographs below, measured from Swift.
pub(crate) fn is_number(g: &str) -> bool {
    let Some(c) = g.chars().next() else { return false };
    if c.is_numeric() {
        return true;
    }
    let v = c as u32;
    NUMERIC_IDEOGRAPHS.iter().any(|&(lo, hi)| (lo..=hi).contains(&v))
}

/// Swift `Character.isASCII`.
pub(crate) fn is_ascii(g: &str) -> bool {
    g.is_ascii()
}

/// `(name as NSString).pathExtension` (measured: the last component without trailing slashes; nothing when the dot
/// is its first character, when nothing follows the dot, or when what follows holds a space).
pub(crate) fn path_extension(name: &str) -> &str {
    let mut path = name;
    while path.len() > 1 && path.ends_with('/') {
        path = &path[..path.len() - 1];
    }
    let component = match path.rfind('/') {
        Some(slash) => &path[slash + 1..],
        None => path,
    };
    match component.rfind('.') {
        Some(0) | None => "",
        Some(dot) => {
            let ext = &component[dot + 1..];
            if ext.contains(' ') { "" } else { ext }
        }
    }
}

const NUMERIC_IDEOGRAPHS: &[(u32, u32)] = &[
    (0x3405, 0x3405), (0x3483, 0x3483), (0x382a, 0x382a), (0x3b4d, 0x3b4d), (0x4e00, 0x4e00), (0x4e03, 0x4e03),
    (0x4e07, 0x4e07), (0x4e09, 0x4e09), (0x4e24, 0x4e24), (0x4e5d, 0x4e5d), (0x4e8c, 0x4e8c), (0x4e94, 0x4e94),
    (0x4e96, 0x4e96), (0x4eac, 0x4eac), (0x4ebf, 0x4ec0), (0x4edf, 0x4edf), (0x4ee8, 0x4ee8), (0x4f0d, 0x4f0d),
    (0x4f70, 0x4f70), (0x4fe9, 0x4fe9), (0x5006, 0x5006), (0x5104, 0x5104), (0x5146, 0x5146), (0x5169, 0x5169),
    (0x516b, 0x516b), (0x516d, 0x516d), (0x5341, 0x5341), (0x5343, 0x5345), (0x534c, 0x534c), (0x53c1, 0x53c4),
    (0x56db, 0x56db), (0x58f1, 0x58f1), (0x58f9, 0x58f9), (0x5e7a, 0x5e7a), (0x5efe, 0x5eff), (0x5f0c, 0x5f0e),
    (0x5f10, 0x5f10), (0x62d0, 0x62d0), (0x62fe, 0x62fe), (0x634c, 0x634c), (0x67d2, 0x67d2), (0x6d1e, 0x6d1e),
    (0x6f06, 0x6f06), (0x7396, 0x7396), (0x767e, 0x767e), (0x7695, 0x7695), (0x79ed, 0x79ed), (0x8086, 0x8086),
    (0x842c, 0x842c), (0x8cae, 0x8cae), (0x8cb3, 0x8cb3), (0x8d30, 0x8d30), (0x920e, 0x920e), (0x94a9, 0x94a9),
    (0x9621, 0x9621), (0x9646, 0x9646), (0x964c, 0x964c), (0x9678, 0x9678), (0x96f6, 0x96f6), (0xf96b, 0xf96b),
    (0xf973, 0xf973), (0xf978, 0xf978), (0xf9b2, 0xf9b2), (0xf9d1, 0xf9d1), (0xf9d3, 0xf9d3), (0xf9fd, 0xf9fd),
    (0x12038, 0x12039), (0x12079, 0x12079), (0x12226, 0x12226), (0x1222b, 0x1222b), (0x1230b, 0x1230b),
    (0x1230d, 0x1230d), (0x12399, 0x12399), (0x20001, 0x20001), (0x20064, 0x20064), (0x200e2, 0x200e2),
    (0x20121, 0x20121), (0x2092a, 0x2092a), (0x20983, 0x20983), (0x2098c, 0x2098c), (0x2099c, 0x2099c),
    (0x20aea, 0x20aea), (0x20afd, 0x20afd), (0x20b19, 0x20b19), (0x22390, 0x22390), (0x22998, 0x22998),
    (0x23b1b, 0x23b1b), (0x2626d, 0x2626d), (0x2f890, 0x2f890),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn graphemes_decide_prefixes_and_splits() {
        assert!(!has_prefix(">\u{301}x", ">"));
        assert!(!has_prefix("e\u{301}", "e"));
        assert!(has_prefix("abc", ""));
        assert!(!contains("a>\u{301}", ">"));
        assert!(!has_suffix("wrote:\u{301}", "wrote:"));
        assert_eq!(components("a\r\nb", "\n"), vec!["a\r", "b"]);
        assert_eq!(components("x\u{301}|y", "|"), vec!["x\u{301}", "y"]);
        assert_eq!(components("a|\u{301}b", "|"), vec!["a|\u{301}b"]);
        assert_eq!(split_keeping_empty("abc\r\ndef", "\n").len(), 1);
        assert_eq!(lowercased("ΣΑΣ"), "σασ");
        assert!(is_number("一"));
        assert!(is_number("²"));
        assert_eq!(trim_whitespaces(" \u{301}x").chars().map(|c| c as u32).collect::<Vec<_>>(), vec![0x301, 0x78]);
        assert_eq!(trim_whitespaces("\u{200B}a\r"), "a\r");
    }

    #[test]
    fn path_extensions_are_those_of_nsstring() {
        for (path, ext) in [
            ("app.ts", "ts"), (".bashrc", ""), ("a.b/c", ""), ("a.tar.gz", "gz"), ("x.T S", ""), ("dir.d/", "d"),
            ("a.", ""), ("a..b", "b"), ("/x/y.MD", "MD"), ("foo.ts/", "ts"), ("a.b c", ""), ("a.b\tc", "b\tc"),
            ("a.é", "é"), ("a.b//", "b"), (".", ""), ("..", ""), ("/a/.b.c", "c"), ("a.b.", ""), ("a.b?", "b?"),
        ] {
            assert_eq!(path_extension(path), ext, "{path}");
        }
    }
}
