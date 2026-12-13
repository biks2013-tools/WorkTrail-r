//! Swift's and Foundation's string operations that Rust's own do not match, for the ports.

use unicode_segmentation::UnicodeSegmentation;

/// Swift's `String.lowercased()`: each scalar's own lowercase mapping, without context (a final "Σ" becomes "σ",
/// not "ς", unlike Rust's `str::to_lowercase`).
pub fn lowercased(text: &str) -> String {
    text.chars().flat_map(char::to_lowercase).collect()
}

/// Foundation's `CharacterSet.whitespaces`: tab and the space separators (Unicode Zs); not the newlines.
pub fn is_whitespace(c: char) -> bool {
    matches!(
        c,
        '\t' | ' ' | '\u{A0}' | '\u{1680}' | '\u{2000}'..='\u{200A}' | '\u{202F}' | '\u{205F}' | '\u{3000}'
    )
}

/// `trimmingCharacters(in: .whitespaces)`.
pub fn trim_whitespaces(text: &str) -> &str {
    text.trim_matches(is_whitespace)
}

/// Swift's `split(separator:)`: the parts between separators, without the empty ones.
pub fn parts(text: &str, separator: char) -> Vec<&str> {
    text.split(separator).filter(|part| !part.is_empty()).collect()
}

/// `text.dropFirst(count)`: the text without its first `count` characters (grapheme clusters).
pub fn drop_first(text: &str, count: usize) -> &str {
    match text.grapheme_indices(true).nth(count) {
        Some((at, _)) => &text[at..],
        None => "",
    }
}
