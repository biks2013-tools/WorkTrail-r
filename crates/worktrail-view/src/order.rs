//! The comparisons the Swift sorts use, in one place.
//!
//! - [`standard`] is Foundation's `localizedStandardCompare` (and `.localizedStandard` of a `KeyPathComparator`,
//!   which is also what a `KeyPathComparator` over a `String` key path uses when it names no comparator): the
//!   options `[.caseInsensitive, .numeric, .widthInsensitive, .forcedOrdering]` in the current locale. Here it is
//!   the ICU root collation at tertiary strength with numeric ordering, and, for two strings that collation finds
//!   equal, the tie-break Foundation's "forced ordering" was measured to make (see [`forced`]).
//! - [`swift`] is Swift's `<` on `String`: by Unicode scalar values (Swift compares the NFC forms; no normalization
//!   is done here, so a text that is not NFC may order differently).
//! - [`by_less`] turns a Swift "is ordered before" predicate into an [`Ordering`] for Rust's stable sorts.
//!
//! - [`Search`] is Foundation's `range(of:options: [.caseInsensitive, .diacriticInsensitive]) != nil`, by the ICU root
//!   collation at primary strength.
//!
//! A `Collator` is neither `Send` nor `Sync`, so none is kept: every sort builds one [`Standard`] for itself.

use std::cmp::Ordering;

use icu_collator::options::{CollatorOptions, Strength};
use icu_collator::preferences::CollationNumericOrdering;
use icu_collator::{CollatorBorrowed, CollatorPreferences};
use unicode_segmentation::UnicodeSegmentation;

/// Foundation's `localizedStandardCompare`, built once for a sort.
pub struct Standard {
    collator: CollatorBorrowed<'static>,
}

impl Standard {
    /// The root collation (the user's locale is en_US, whose collation is the root's), tertiary, numeric.
    pub fn new() -> Self {
        let mut prefs = CollatorPreferences::default();
        prefs.numeric_ordering = Some(CollationNumericOrdering::True);
        let mut options = CollatorOptions::default();
        options.strength = Some(Strength::Tertiary);
        let collator = CollatorBorrowed::try_new(prefs, options).expect("the root collation is compiled in");
        Standard { collator }
    }

    /// `a.localizedStandardCompare(b)`: never `Equal` for two different strings (forced ordering).
    pub fn compare(&self, a: &str, b: &str) -> Ordering {
        match self.collator.compare(a, b) {
            Ordering::Equal => forced(a, b),
            other => other,
        }
    }
}

impl Default for Standard {
    fn default() -> Self {
        Self::new()
    }
}

/// `a.localizedStandardCompare(b)` for a single comparison (builds a collator; use [`Standard`] in a sort).
pub fn standard(a: &str, b: &str) -> Ordering {
    Standard::new().compare(a, b)
}

/// What Foundation's forced ordering does with two strings the collation finds equal, as measured on macOS 26:
/// walking both in UTF-16 code units from the left, the first difference decides; a run of ASCII digits against
/// a run of ASCII digits is decided by its length first (the longer, with more leading zeros, comes after:
/// "1" < "01", "x1y" < "x01y"), then unit by unit; anything else by the code unit ("e\u{301}" < "é", "1" < "１");
/// a string that is a beginning of the other comes first.
pub fn forced(a: &str, b: &str) -> Ordering {
    let x: Vec<u16> = a.encode_utf16().collect();
    let y: Vec<u16> = b.encode_utf16().collect();
    let digit = |u: u16| (0x30..=0x39).contains(&u);
    let (mut i, mut j) = (0, 0);
    loop {
        match (x.get(i), y.get(j)) {
            (None, None) => return Ordering::Equal,
            (None, Some(_)) => return Ordering::Less,
            (Some(_), None) => return Ordering::Greater,
            (Some(&p), Some(&q)) if digit(p) && digit(q) => {
                let ei = i + x[i..].iter().take_while(|&&u| digit(u)).count();
                let ej = j + y[j..].iter().take_while(|&&u| digit(u)).count();
                let order = (ei - i).cmp(&(ej - j)).then_with(|| x[i..ei].cmp(&y[j..ej]));
                if order != Ordering::Equal {
                    return order;
                }
                (i, j) = (ei, ej);
            }
            (Some(&p), Some(&q)) => {
                if p != q {
                    return p.cmp(&q);
                }
                i += 1;
                j += 1;
            }
        }
    }
}

/// Swift's `a < b` on `String`, as an [`Ordering`]: by Unicode scalar values.
pub fn swift(a: &str, b: &str) -> Ordering {
    a.chars().cmp(b.chars())
}

/// The [`Ordering`] of a Swift `sorted { a, b in … }` predicate: `Less` when `a` goes first, `Greater` when `b`
/// does, `Equal` (kept in place by a stable sort) when neither.
pub fn by_less<T>(a: &T, b: &T, less: impl Fn(&T, &T) -> bool) -> Ordering {
    if less(a, b) {
        Ordering::Less
    } else if less(b, a) {
        Ordering::Greater
    } else {
        Ordering::Equal
    }
}

/// `haystack.range(of: needle, options: [.caseInsensitive, .diacriticInsensitive]) != nil`, built once for many
/// searches. Done as an equality of the ICU root collation at primary strength (letters only: case and accents
/// set aside, "ß" as "ss", "ﬁ" as "fi", "ς" as "σ") between the needle and every part of the haystack that starts
/// and ends at a character (grapheme) boundary. Unlike Foundation it also sets aside width ("ａ" is "a") and
/// whatever else the collation puts below the primary level; a Unicode normalization crate would be the direct tool.
pub struct Search {
    collator: CollatorBorrowed<'static>,
}

impl Search {
    pub fn new() -> Self {
        let mut options = CollatorOptions::default();
        options.strength = Some(Strength::Primary);
        let collator =
            CollatorBorrowed::try_new(CollatorPreferences::default(), options).expect("the root collation is compiled in");
        Search { collator }
    }

    pub fn contains(&self, haystack: &str, needle: &str) -> bool {
        if needle.is_empty() {
            return false;
        }
        let mut bounds: Vec<usize> = haystack.grapheme_indices(true).map(|(at, _)| at).collect();
        bounds.push(haystack.len());
        // A folded letter can stand for up to three ("ﬃ"), or a third of one: parts far longer or shorter are not tried.
        let wanted = needle.chars().count();
        let (least, most) = (wanted.div_ceil(4), wanted * 4 + 4);
        for (k, &start) in bounds.iter().enumerate() {
            for &end in &bounds[k + 1..] {
                let part = &haystack[start..end];
                let length = part.chars().count();
                if length > most {
                    break;
                }
                if length >= least && self.collator.compare(part, needle) == Ordering::Equal {
                    return true;
                }
            }
        }
        false
    }
}

impl Default for Search {
    fn default() -> Self {
        Self::new()
    }
}
