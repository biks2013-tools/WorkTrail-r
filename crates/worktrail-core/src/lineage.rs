//! What upstream's src/lineage.ts gives the comparing of two versions: the words of a page and the pages of one
//! version against those of another. The rest of that file (the workstreams) is not ported yet.

use crate::text::js_re;
use std::collections::{HashMap, HashSet};

pub fn squeeze(page: &str) -> String {
    crate::text::js_trim(&js_re!(r"{S}+").replace_all(page, " ")).to_lowercase()
}

pub fn words(page: &str) -> Vec<String> {
    js_re!(r"[\p{L}\p{N}]+").find_iter(&squeeze(page)).map(|m| m.as_str().to_string()).collect()
}

#[derive(Debug, Clone, PartialEq)]
pub struct PageChange {
    pub page: usize,
    /// "same", "changed" or "new".
    pub state: &'static str,
    /// The page of the earlier version it matches.
    pub was: Option<usize>,
}

/// The pages of `child` against those of `parent`: the same, changed (and which page it was) or new, and the
/// pages of `parent` that are in none. `numbered: false` is for parts that carry no page numbers (sections,
/// paragraphs): there a number that differs is a change like any other word.
pub fn changes(parent: &[String], child: &[String], numbered: bool) -> (Vec<PageChange>, Vec<usize>) {
    // A page is the same when it says the same words as often: their order is the reader's and differs between
    // two exports. Its own number and the count of pages may differ ("12 of 40").
    let same_words = |old: &[String], now: &[String], allowed: &[String]| -> bool {
        let mut count: HashMap<&str, i64> = HashMap::new();
        for w in old {
            *count.entry(w).or_insert(0) += 1;
        }
        for w in now {
            *count.entry(w).or_insert(0) -= 1;
        }
        count.iter().all(|(w, n)| *n == 0 || allowed.iter().any(|a| a == w))
    };
    let told: Vec<Vec<String>> = parent.iter().map(|p| words(p)).collect();
    let before: Vec<HashSet<&str>> = told.iter().map(|w| w.iter().map(String::as_str).collect()).collect();
    let mut used: HashSet<usize> = HashSet::new();
    let mut pages = Vec::new();
    for (i, p) in child.iter().enumerate() {
        let said = words(p);
        let now: HashSet<&str> = said.iter().map(String::as_str).collect();
        let mut best = 0.0f64;
        let mut at: Option<usize> = None;
        for (j, old) in before.iter().enumerate() {
            if used.contains(&j) {
                continue;
            }
            let both = now.iter().filter(|w| old.contains(*w)).count();
            let either = now.len() + old.len() - both;
            // Two pages without words (pictures) in the same place count as the same page.
            let alike = if either == 0 { if i == j { 1.0 } else { 0.0 } } else { both as f64 / either as f64 };
            if alike > best {
                best = alike;
                at = Some(j);
            }
        }
        // A page that kept about half of its words was changed.
        let numbers: Vec<String> = if numbered { vec![(i + 1).to_string(), at.map_or(0, |at| at + 1).to_string(), parent.len().to_string(), child.len().to_string()] } else { Vec::new() };
        let state = match at {
            Some(at) if same_words(&told[at], &said, &numbers) => "same",
            _ if best >= 0.45 => "changed",
            _ => "new",
        };
        if let (Some(at), true) = (at, state != "new") {
            used.insert(at);
        }
        pages.push(PageChange { page: i + 1, state, was: if state == "new" { None } else { at.map(|at| at + 1) } });
    }
    (pages, (1..=parent.len()).filter(|n| !used.contains(&(n - 1))).collect())
}

/// The first line of a page that says something: its title, most of the time. Port of `pageTitle` of
/// src/workstreams.ts.
pub fn page_title(page: &str) -> String {
    for line in js_re!(r"\n|{S}{3,}").split(page) {
        let clean = crate::text::js_trim(line);
        if crate::text::utf16_len(clean) >= 4 && !js_re!(r"^[0-9{S}./-]+$").is_match(clean) {
            return crate::text::utf16_slice(clean, 0, 90);
        }
    }
    String::new()
}

// From files and the text of their pages: which files are the same version of a document, and which version each
// one was made from. No file system, no dates of today: the same input gives the same answer.
//
//   - A version is a text. The same text met in several emails (a forward, a reply) is one version with several
//     sightings; so are the PDF and the PowerPoint of one deck (same name, same number of pages, days apart).
//     Its id is a hash of the text, so it stays the same when more mail is saved.
//   - A link says what a version was made from, with the evidence: how much text the two share (word sequences,
//     without the ones most of the node's files carry: footers, notices) and how alike their names are without
//     dates and version endings. "revision": the same name and shared text. "built": another name, shared text.
//     "draws": a second source some of its pages come from. "related": the same name but little shared text,
//     never between two files of one email. Only the first two can be `strong`.

use crate::hash::sha1_hex;
use crate::text::{compare, is_js_space, js_trim, utf16_len};

#[derive(Debug, Clone)]
pub struct Sighting {
    pub file: String,
    pub name: String,
    pub size: f64,
    /// When its email was sent.
    pub at: String,
    /// What tells its email from the others.
    pub email: String,
    /// The text of its pages; none when the file could not be read.
    pub pages: Option<Vec<String>>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Link {
    pub from: String,
    /// "revision", "built", "draws" or "related".
    pub kind: &'static str,
    /// The share of text the two have in common, 0 to 1.
    pub text: f64,
    /// How alike the names are, 0 to 1.
    pub name: f64,
    pub strong: bool,
}

#[derive(Debug, Clone)]
pub struct Changes {
    pub against: String,
    pub pages: Vec<PageChange>,
    pub removed: Vec<usize>,
}

#[derive(Debug, Clone)]
pub struct Version {
    pub id: String,
    pub name: String,
    /// The version ending of the name ("v2", "vpreread"), or "".
    pub label: String,
    pub first: String,
    pub pages: usize,
    pub formats: Vec<String>,
    pub sightings: Vec<Sighting>,
    pub links: Vec<Link>,
    /// Against the first link's version: none when one of the two has no text.
    pub changes: Option<Changes>,
    /// The text shown and compared: of the PDF when there is one.
    pub text: Vec<String>,
}

const COMMON: [&str; 11] = ["the", "of", "for", "and", "in", "to", "on", "a", "an", "with", "by"];
const VERSION: &str = r"(?:{S}|[_-])+(v(?:{S}|[._])?[\p{L}\p{N}.]*)((?:(?:{S}|[_-])+(?:wip|font fixes))*)$";

fn format_of(name: &str) -> String {
    js_re!(r"\.([A-Za-z0-9]{2,5})$").captures(name).map(|m| m[1].to_lowercase()).unwrap_or_default()
}

fn base(name: &str) -> String {
    let cut = if format_of(name).is_empty() { name } else { &name[..name.rfind('.').unwrap_or(name.len())] };
    js_trim(&cut.to_lowercase()).to_string()
}

/// A name without its extension, numbers in brackets and dates written as digits.
fn plain(name: &str) -> String {
    let bare = js_re!(r"\[[0-9]+\]|\([0-9]+\)").replace_all(&base(name), "").into_owned();
    // Upstream's /(^|[\s_-])(\d{8}|\d{6})(?=[\s_-]|$)/g, by hand: eight or six digits that stand alone between
    // spaces, "_" or "-" (or an end of the name) become a space, with the separator before them.
    let chars: Vec<char> = bare.chars().collect();
    let sep = |c: char| is_js_space(c) || c == '_' || c == '-';
    let mut out = String::new();
    let mut i = 0;
    while i < chars.len() {
        let mut end = None;
        let starts: [Option<usize>; 2] = [(i == 0).then_some(0), sep(chars[i]).then_some(1)];
        'found: for start in starts.into_iter().flatten() {
            for len in [8, 6] {
                let (from, to) = (i + start, i + start + len);
                if to <= chars.len() && chars[from..to].iter().all(char::is_ascii_digit) && (to == chars.len() || sep(chars[to])) {
                    end = Some(to);
                    break 'found;
                }
            }
        }
        match end {
            Some(to) => {
                out.push(' ');
                i = to;
            }
            None => {
                out.push(chars[i]);
                i += 1;
            }
        }
    }
    js_trim(&out).to_string()
}

pub fn version_label(name: &str) -> String {
    let plain = plain(name);
    match js_re!(VERSION).captures(&plain) {
        Some(m) => {
            let whole = format!("{}{}", &m[1], m.get(2).map_or("", |g| g.as_str()));
            whole.trim_matches(|c: char| is_js_space(c) || c == '_' || c == '-').to_string()
        }
        None => String::new(),
    }
}

fn name_words(name: &str) -> HashSet<String> {
    let plain = plain(name);
    let without = js_re!(VERSION).replace(&plain, "").into_owned();
    let without = js_re!(r"(?:{S}|[_-])+(draft|final|clean|updated|revised|copy|shared|proposal)$").replace(&without, "").into_owned();
    js_re!(r"[^\p{L}\p{N}]+").split(&without).filter(|w| utf16_len(w) > 1 && !COMMON.contains(w)).map(str::to_string).collect()
}

/// JavaScript's FNV-1a over the UTF-16 units of a text, as upstream counts it (`Math.imul`).
fn fnv(text: &str) -> u32 {
    let mut h: u32 = 0x811c9dc5;
    for unit in text.encode_utf16() {
        h = (h ^ u32::from(unit)).wrapping_mul(0x0100_0193);
    }
    h
}

/// Every run of five words of a page, as numbers.
fn runs(page: &str) -> HashSet<u32> {
    let w = words(page);
    let mut out = HashSet::new();
    let mut i = 0;
    while i + 5 <= w.len() {
        out.insert(fnv(&w[i..i + 5].join(" ")));
        i += 1;
    }
    out
}

fn shared(a: &HashSet<u32>, b: &HashSet<u32>) -> usize {
    let (small, large) = if a.len() <= b.len() { (a, b) } else { (b, a) };
    small.iter().filter(|x| large.contains(x)).count()
}

/// The days between two moments; none when one of them is no date.
fn days(a: &str, b: &str) -> Option<f64> {
    Some((crate::dates::parse_ms(a)? - crate::dates::parse_ms(b)?).abs() / 86_400_000.0)
}

struct Text {
    pages: Vec<String>,
    runs: Vec<HashSet<u32>>,
    all: HashSet<u32>,
}

struct Work {
    id: String,
    sightings: Vec<Sighting>,
    /// By format, in the order they were met: the pages' text and their runs of words.
    texts: Vec<(String, Text)>,
    words: HashSet<String>,
    links: Vec<Link>,
}

impl Work {
    fn text(&self, format: &str) -> Option<&Text> {
        self.texts.iter().find(|(f, _)| f == format).map(|(_, t)| t)
    }

    fn first(&self) -> Option<&Text> {
        self.texts.first().map(|(_, t)| t)
    }
}

fn readable(pages: &Option<Vec<String>>) -> Option<&Vec<String>> {
    pages.as_ref().filter(|pages| pages.iter().map(|p| utf16_len(&squeeze(p))).sum::<usize>() >= 200)
}

/// The text two versions are compared by: of a format both have, else of each one's first.
fn pair<'a>(a: &'a Work, b: &'a Work) -> Option<(&'a Text, &'a Text)> {
    for f in ["pdf", "pptx", "docx", "xlsx"] {
        if let (Some(x), Some(y)) = (a.text(f), b.text(f)) {
            return Some((x, y));
        }
    }
    Some((a.first()?, b.first()?))
}

fn name_alike(a: &Work, b: &Work) -> f64 {
    let both = a.words.iter().filter(|w| b.words.contains(*w)).count();
    let either = a.words.len() + b.words.len() - both;
    if either == 0 { 0.0 } else { both as f64 / either as f64 }
}

fn round2(n: f64) -> f64 {
    (n * 100.0 + 0.5).floor() / 100.0
}

pub fn lineage(sightings: &[Sighting]) -> Vec<Version> {
    // Versions: the same text is the same version.
    let mut sorted: Vec<&Sighting> = sightings.iter().collect();
    sorted.sort_by(|a, b| compare(&a.at, &b.at).then_with(|| compare(&a.file, &b.file)));
    let mut by_text: Vec<Work> = Vec::new();
    for s in sorted {
        let key = match readable(&s.pages) {
            Some(pages) => sha1_hex(pages.iter().map(|p| squeeze(p)).collect::<Vec<_>>().join("\u{c}").as_bytes()),
            None => sha1_hex(format!("file\0{}\0{}", s.name.to_lowercase(), worktrail_office::js::number(s.size)).as_bytes()),
        };
        let key = key[..12].to_string();
        let at = match by_text.iter().position(|w| w.id == key) {
            Some(at) => at,
            None => {
                let mut work = Work { id: key, sightings: Vec::new(), texts: Vec::new(), words: HashSet::new(), links: Vec::new() };
                if let Some(pages) = readable(&s.pages) {
                    let page_runs: Vec<HashSet<u32>> = pages.iter().map(|p| runs(p)).collect();
                    let all = page_runs.iter().flatten().copied().collect();
                    work.texts.push((format_of(&s.name), Text { pages: pages.clone(), runs: page_runs, all }));
                }
                by_text.push(work);
                by_text.len() - 1
            }
        };
        by_text[at].sightings.push(s.clone());
    }

    // Runs of words that most versions carry say nothing about where a version comes from.
    let mut met: HashMap<u32, usize> = HashMap::new();
    for w in &by_text {
        for (_, t) in &w.texts {
            for r in &t.all {
                *met.entry(*r).or_insert(0) += 1;
            }
        }
    }
    let many = 10usize.max((by_text.len() as f64 * 0.3).ceil() as usize);
    for w in &mut by_text {
        for (_, t) in &mut w.texts {
            t.all.retain(|r| met[r] <= many);
            let all = &t.all;
            for page in &mut t.runs {
                page.retain(|r| all.contains(r));
            }
        }
    }

    // One version in two formats, or sent again with a touch that is not a change.
    let mut versions: Vec<Work> = Vec::new();
    for v in by_text {
        let count = v.first().map_or(0, |t| t.pages.len());
        let same = versions.iter().position(|u| {
            let (head, first) = (&u.sightings[0], &v.sightings[0]);
            if base(&head.name) != base(&first.name) || u.first().map_or(0, |t| t.pages.len()) != count || count == 0 {
                return false;
            }
            let Some((x, y)) = u.texts.iter().find_map(|(f, x)| v.text(f).map(|y| (x, y))) else {
                return days(&head.at, &first.at).is_some_and(|d| d <= 3.0);
            };
            let least = x.all.len().min(y.all.len());
            least > 0 && shared(&x.all, &y.all) as f64 / least as f64 >= 0.97
        });
        match same {
            Some(at) => {
                let same = &mut versions[at];
                same.sightings.extend(v.sightings);
                for (f, t) in v.texts {
                    if same.text(&f).is_none() {
                        same.texts.push((f, t));
                    }
                }
            }
            None => versions.push(v),
        }
    }

    // Words that most names carry (the client, the project) do not tell one document from another.
    let named: Vec<HashSet<String>> = versions.iter().map(|v| name_words(&v.sightings[0].name)).collect();
    let mut in_names: HashMap<&str, usize> = HashMap::new();
    for set in &named {
        for w in set {
            *in_names.entry(w).or_insert(0) += 1;
        }
    }
    let total = versions.len();
    for (v, set) in versions.iter_mut().zip(&named) {
        v.words = set.iter().filter(|w| total < 6 || in_names[w.as_str()] as f64 <= total as f64 * 0.4).cloned().collect();
    }

    // What each version was made from: the best of the earlier ones.
    for i in 0..versions.len() {
        let (earlier, rest) = versions.split_at_mut(i);
        let v = &mut rest[0];
        let mut best: Option<(f64, Link, usize)> = None;
        for (at, u) in earlier.iter().enumerate() {
            let alike = name_alike(u, v);
            let mut text = 0.0f64;
            if let Some((x, y)) = pair(u, v) {
                let both = shared(&x.all, &y.all) as f64;
                let cover = if y.all.is_empty() { 0.0 } else { both / y.all.len() as f64 };
                let back = if x.all.len() >= 40 { both / x.all.len() as f64 } else { 0.0 };
                text = cover.max(back);
            }
            let together = u.sightings.iter().any(|a| v.sightings.iter().any(|b| a.email == b.email));
            let kind = if text >= 0.2 {
                if alike >= 0.6 { "revision" } else { "built" }
            } else if alike >= 0.6 && !together {
                "related"
            } else {
                continue;
            };
            let score = text + 0.5 * alike;
            // Of two that are as good, the later one: a version follows the latest it looks like.
            if best.as_ref().is_none_or(|(best_score, _, _)| score >= best_score - 0.03) {
                let top = score.max(best.as_ref().map_or(0.0, |(s, _, _)| *s));
                let link = Link { from: u.id.clone(), kind, text: round2(text), name: round2(alike), strong: kind == "revision" || (kind == "built" && text >= 0.5) };
                best = Some((top, link, at));
            }
        }
        let Some((_, link, of)) = best else { continue };
        v.links.push(link);
        // A second source: pages the first does not have and another earlier version does.
        let Some(mine) = pair(&earlier[of], v) else { continue };
        let left: Vec<&HashSet<u32>> = mine.1.runs.iter().filter(|page| page.len() >= 8 && (shared(page, &mine.0.all) as f64 / page.len() as f64) < 0.4).collect();
        if (left.len() as f64) < 2f64.max(0.2 * mine.1.runs.len() as f64) {
            continue;
        }
        let mut second: Option<(usize, usize)> = None;
        for (at, u) in earlier.iter().enumerate() {
            if at == of {
                continue;
            }
            let Some(other) = pair(u, v) else { continue };
            let hits = left.iter().filter(|page| shared(page, &other.0.all) as f64 / page.len() as f64 >= 0.6).count();
            if hits as f64 >= 2f64.max(0.5 * left.len() as f64) && second.is_none_or(|(most, _)| hits >= most) {
                second = Some((hits, at));
            }
        }
        if let Some((hits, at)) = second {
            let link = Link { from: earlier[at].id.clone(), kind: "draws", text: round2(hits as f64 / mine.1.runs.len() as f64), name: round2(name_alike(&earlier[at], v)), strong: false };
            v.links.push(link);
        }
    }

    versions
        .iter()
        .map(|v| {
            let first = &v.sightings[0];
            let shown = v.text("pdf").or_else(|| v.first());
            let parent = v.links.first().and_then(|l| versions.iter().find(|u| u.id == l.from));
            let texts = parent.and_then(|parent| pair(parent, v).map(|texts| (parent, texts)));
            let mut formats: Vec<String> = Vec::new();
            for s in &v.sightings {
                let f = format_of(&s.name);
                if !formats.contains(&f) {
                    formats.push(f);
                }
            }
            crate::text::js_sort(&mut formats);
            Version {
                id: v.id.clone(),
                name: first.name.clone(),
                label: version_label(&first.name),
                first: first.at.clone(),
                pages: shown.map_or(0, |t| t.pages.len()),
                formats,
                sightings: v.sightings.clone(),
                links: v.links.clone(),
                changes: texts.map(|(parent, (x, y))| {
                    let (pages, removed) = changes(&x.pages, &y.pages, true);
                    Changes { against: parent.id.clone(), pages, removed }
                }),
                text: shown.map(|t| t.pages.clone()).unwrap_or_default(),
            }
        })
        .collect()
}
