//! Port of src/disclaimers.ts — finding the boilerplate mail systems append to emails: confidentiality and
//! liability notices, privacy notices, "external email" banners. The rules read what the text says (English and
//! Greek), not how often it repeats. The user reviews every part before anything is removed.
//!
//! The patterns are upstream's, written for the `regex` library so that they mean the same: `\b` is ASCII's
//! (which is why the two Greek banner rules that end in it match only before a Latin letter or a digit, as
//! upstream; Worktree's BUG-043).

use crate::hash::sha256_hex;
use crate::text::{is_js_space, js_re, js_trim, utf16_len};
use regex::Regex;
use serde_json::{Value, json};
use std::sync::OnceLock;
use unicode_normalization::UnicodeNormalization;

struct Rule {
    reason: &'static str,
    pattern: Regex,
    /// A second thing the text must also say, for patterns that ordinary sentences can match.
    also: Option<Regex>,
}

fn rule(reason: &'static str, pattern: &str) -> Rule {
    Rule { reason, pattern: Regex::new(pattern).expect("the pattern is valid"), also: None }
}

/// Matched against a paragraph (its lines joined), without accents and in lower case.
fn paragraph_rules() -> &'static [Rule] {
    static RULES: OnceLock<Vec<Rule>> = OnceLock::new();
    RULES.get_or_init(|| {
        vec![
            Rule {
                reason: "confidentiality notice",
                pattern: Regex::new(r"(?-u:\b)(is|are|may be) (strictly )?(confidential|privileged)(?-u:\b)").expect("valid"),
                also: Some(Regex::new(r"(recipient|addressee|in error|intended|notify|delete)").expect("valid")),
            },
            rule("confidentiality notice", r"intended (solely|only|exclusively)? ?for the (use of the )?(addressee|named|individual|person|recipient|entity)"),
            rule("confidentiality notice", r"if you (are not|have received)[^.]{0,40}(intended recipient|in error)"),
            rule("confidentiality notice", r"(disclosure|copying|distribution|dissemination)[^.]{0,120}(prohibited|forbidden|unauthori[sz]ed|not permitted)"),
            rule("confidentiality notice", r"εμπιστευτικ[^.]{0,120}παραληπτ"),
            rule("confidentiality notice", r"(προοριζομενος|αναφερομενος) παραληπτης"),
            rule("confidentiality notice", r"(αποκαλυψη|αναπαραγωγη|διανομη)[^.]{0,120}απαγορευεται"),
            rule("liability notice", r"(does not|do not|cannot) accept (any )?(legal )?(responsibility|liability)"),
            rule("liability notice", r"views (or|and) opinions[^.]{0,80}(solely|those of the (author|sender))"),
            rule("liability notice", r"cannot be guaranteed[^.]{0,80}(secure|error|virus)"),
            rule("liability notice", r"free (of|from) (any )?(viruses|errors)"),
            rule("liability notice", r"δεν (αποδεχεται|φερει)[^.]{0,40}ευθυνη"),
            rule("liability notice", r"απαλλαγμενη ιων"),
            rule("liability notice", r"οι αποψεις που διατυπωνονται"),
            rule("privacy notice", r"personal data[^.]{0,120}privacy (policy|notice|statement)"),
            rule("privacy notice", r"προστασιας (των )?δεδομενων προσωπικου χαρακτηρα"),
            rule("phishing notice", r"purports to be from"),
            rule("phishing notice", r"αμφιβολιες σχετικα με την προελευση"),
            rule("environment note", r"consider the environment before printing"),
        ]
    })
}

/// Matched against the start of one line (after any >>> or other marks): banners that sit on a line of their
/// own, often above the text.
fn line_rules() -> &'static [Rule] {
    static RULES: OnceLock<Vec<Rule>> = OnceLock::new();
    RULES.get_or_init(|| {
        vec![
            rule("external-email banner", r"^(caution|warning|attention)!? ?:? ?(this )?(is an )?external (e-?mail|sender)"),
            rule("external-email banner", r"^this (e-?mail|message) (originated|came|comes) from outside (of )?(the|your|our) organi[sz]ation"),
            rule("external-email banner", r"^προσοχη!? ?:? ?εξωτερικο (μηνυμα|email|e-mail)"),
            rule("external-email banner", r"^this (e-?mail|message) (originated|came|comes|was sent|has been sent) from outside(?-u:\b)"),
            rule("external-email banner", r"^do not (open|click)[^.]{0,60}(attachments?|links?)[^.]{0,140}(sender|trust|safe|content)"),
            rule("external-email banner", r"^verify the sender before(?-u:\b)"),
            rule("external-email banner", r"^([\p{L}\p{N}&.\- ]{1,30}\| ?)?security notice$"),
            rule("external-email banner", r"^(αυτο )?το (μηνυμα|email|e-mail) (προερχεται|εσταλη|ηρθε) (απο )?εκτος(?-u:\b)"),
            rule("external-email banner", r"^μην ανοιγετε (τα )?(συνημμενα|συνδεσμους)"),
        ]
    })
}

/// A frame of rule lines longer than this is not a notice.
const MAX_FRAME_LINES: usize = 15;

/// A paragraph longer than this is not taken whole: only its lines that match are.
const WHOLE_PARAGRAPH_LIMIT: usize = 1500;

fn plain(line: &str) -> &str {
    let marks = js_re!(r"^(?:{S}*>)+{S}?").find(line).map(|m| m.end()).unwrap_or(0);
    js_trim(&line[marks..])
}

fn folded(text: &str) -> String {
    let decomposed: String = text.nfd().collect();
    let bare = js_re!(r"\p{M}").replace_all(&decomposed, "");
    let lower = bare.to_lowercase();
    // `\s+` to one space.
    let mut out = String::new();
    let mut space = false;
    for c in lower.chars() {
        if is_js_space(c) {
            space = true;
            continue;
        }
        if space {
            out.push(' ');
            space = false;
        }
        out.push(c);
    }
    if space {
        out.push(' ');
    }
    out
}

fn is_rule(line: &str) -> bool {
    let t = plain(line);
    js_re!(r"^(?:[_=+\-*~#.]{S}*){5,}$").is_match(t) || js_re!(r"^\+=+\+$").is_match(t)
}

fn reasons(text: &str, rules: &[Rule]) -> Vec<&'static str> {
    let t = folded(text);
    let mut out: Vec<&'static str> = Vec::new();
    for r in rules {
        if r.pattern.is_match(&t) && r.also.as_ref().is_none_or(|also| also.is_match(&t)) && !out.contains(&r.reason) {
            out.push(r.reason);
        }
    }
    out
}

fn banner(line: &str) -> Vec<&'static str> {
    let text = plain(line);
    reasons(&js_re!(r"^[^\p{L}]+").replace(text, ""), line_rules())
}

/// The first line of the text in body.md: after the headers, which end at the first "---".
pub fn body_start(lines: &[&str]) -> usize {
    lines.iter().position(|line| *line == "---").map(|rule| rule + 1).unwrap_or(0)
}

pub fn body_hash(text: &str) -> String {
    sha256_hex(text.as_bytes())[..12].to_string()
}

fn add(set: &mut Vec<&'static str>, why: &[&'static str]) {
    for w in why {
        if !set.contains(w) {
            set.push(w);
        }
    }
}

/// The parts of a text that are notices: `{id, from, to, reasons, text}` each, lines counted from 0.
pub fn find_disclaimers(text: &str) -> Vec<Value> {
    let lines: Vec<&str> = text.split('\n').collect();
    let start = body_start(&lines);
    let mut flagged: Vec<Option<Vec<&'static str>>> = vec![None; lines.len()];
    let flag = |flagged: &mut Vec<Option<Vec<&'static str>>>, line: usize, why: &[&'static str]| add(flagged[line].get_or_insert_with(Vec::new), why);

    // Paragraphs: runs of lines that are not blank once the quote marks are taken off.
    let mut i = start;
    while i < lines.len() {
        if plain(lines[i]).is_empty() {
            i += 1;
            continue;
        }
        let mut j = i;
        while j + 1 < lines.len() && !plain(lines[j + 1]).is_empty() {
            j += 1;
        }
        let joined = lines[i..=j].iter().map(|l| plain(l)).collect::<Vec<_>>().join(" ");
        let why = reasons(&joined, paragraph_rules());
        // Notices framed by rule lines (+====+ … +====+), taken whole even inside a long paragraph; what is
        // outside the frames in the same paragraph is kept unless it is a notice by itself.
        let mut framed: Vec<Option<Vec<&'static str>>> = vec![None; lines.len()];
        let mut any_frame = false;
        let rules: Vec<usize> = (i..=j).filter(|k| is_rule(lines[*k])).collect();
        for pair in rules.windows(2) {
            let (from, to) = (pair[0], pair[1]);
            if to - from < 2 || to - from > MAX_FRAME_LINES {
                continue;
            }
            let inner = reasons(&lines[from + 1..to].iter().map(|l| plain(l)).collect::<Vec<_>>().join(" "), paragraph_rules());
            if !inner.is_empty() {
                for slot in &mut framed[from..=to] {
                    *slot = Some(inner.clone());
                }
                any_frame = true;
            }
        }
        let own = |k: usize| -> Vec<&'static str> {
            let line = lines[k];
            if utf16_len(plain(line)) > WHOLE_PARAGRAPH_LIMIT {
                return Vec::new();
            }
            let mut all = reasons(line, paragraph_rules());
            all.extend(banner(line));
            all
        };
        if !why.is_empty() && utf16_len(&joined) <= WHOLE_PARAGRAPH_LIMIT && !any_frame {
            for k in i..=j {
                flag(&mut flagged, k, &why);
            }
        } else {
            for (k, frame) in framed.iter().enumerate().take(j + 1).skip(i) {
                let these = frame.clone().unwrap_or_else(|| own(k));
                if !these.is_empty() {
                    flag(&mut flagged, k, &these);
                }
            }
        }
        i = j + 1;
    }

    // Parts: flagged lines with only blank lines between them, plus the rules (____, +====+) around them.
    let mut parts = Vec::new();
    let blank = |k: usize| plain(lines[k]).is_empty();
    let mut k = start;
    while k < lines.len() {
        let Some(first) = &flagged[k] else {
            k += 1;
            continue;
        };
        let (mut from, mut to) = (k, k);
        let mut why = first.clone();
        loop {
            let mut next = to + 1;
            while next < lines.len() && blank(next) {
                next += 1;
            }
            if next < lines.len() && (flagged[next].is_some() || is_rule(lines[next])) {
                if let Some(more) = &flagged[next] {
                    add(&mut why, more);
                }
                to = next;
            } else {
                break;
            }
        }
        loop {
            // `previous` is one more than upstream's, so that it can stand before the first line.
            let mut previous = from;
            while previous > start && blank(previous - 1) {
                previous -= 1;
            }
            if previous > start && is_rule(lines[previous - 1]) {
                from = previous - 1;
            } else {
                break;
            }
        }
        // A rule after the last flagged line belongs to the next text, unless nothing follows it.
        while to > from && flagged[to].is_none() && is_rule(lines[to]) && lines[to + 1..].iter().any(|l| !plain(l).is_empty()) {
            to -= 1;
            while to > from && blank(to) {
                to -= 1;
            }
        }
        parts.push(json!({ "id": format!("{from}-{to}"), "from": from, "to": to, "reasons": why, "text": lines[from..=to].join("\n") }));
        k = to + 1;
    }
    parts
}

/// The text without the given lines (first and last of each range), with the blank lines around each cut folded
/// into one.
pub fn remove_lines(text: &str, ranges: &[(usize, usize)]) -> String {
    let mut kept: Vec<&str> = Vec::new();
    let mut cut = false;
    for (k, line) in text.split('\n').enumerate() {
        if ranges.iter().any(|(from, to)| *from <= k && k <= *to) {
            cut = true;
            continue;
        }
        let empty = plain(line).is_empty();
        let last_empty = kept.last().is_some_and(|last| plain(last).is_empty());
        if empty && last_empty && cut {
            continue;
        }
        if !empty {
            cut = false;
        }
        kept.push(line);
    }
    while kept.last().is_some_and(|last| plain(last).is_empty()) {
        kept.pop();
    }
    format!("{}\n", kept.join("\n"))
}
