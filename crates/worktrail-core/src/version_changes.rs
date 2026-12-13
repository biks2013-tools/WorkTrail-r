//! What changed from one version of a document to the next, in a line of versions the user made (`doc version
//! link`): `doc version changes`. The parts of the later one against those of the earlier, by the matcher of
//! `lineage`: the same, changed (and which part it was), new, and the parts of the earlier one that are gone. For
//! a changed part, on request, the words taken out and put in.
//!
//! The parts are what the kind of file has: pages of a PDF, slides of a PowerPoint file, sheets of an Excel file
//! (`page_text`, cached in the tool's folder); a Word file and a text file are compared by their sections (when
//! they have headings) or their paragraphs. Only text is compared: a file without text is reported as not
//! compared, never as unchanged, and a part without text is told apart (`empty`) and counted in none. Nothing is
//! written but the cache of page texts. Port of src/versionChanges.ts.

use crate::brand::EXECUTABLE;
use crate::errors::{Error, Result};
use crate::lineage::{PageChange, changes, page_title, squeeze, words};
use crate::page_pictures::{Studio, page_pictures};
use crate::page_text::page_texts;
use crate::paths::extname;
use crate::ports::Pdf;
use crate::store::TreeNode;
use crate::text::{is_js_space, js_re, js_trim, utf16_len, utf16_slice};
use serde_json::{Map, Value, json};
use std::collections::{HashMap, HashSet, VecDeque};
use worktrail_contract::DocumentRow;

/// A text file past this is not compared: it would be read whole on every call.
const TEXT_LIMIT: u64 = 5_000_000;
/// More parts than this on a side are not matched (every part is tried against every other).
const PART_LIMIT: usize = 2000;
/// The text of one part given back, in characters, and the words of it that are compared one by one.
const SHOWN: usize = 12_000;
const WORDS: usize = 3000;
/// The rows of a sheet that `page_text` reads.
const SHEET_ROWS: usize = 400;

struct Parts {
    unit: &'static str,
    parts: Vec<String>,
    /// Why its text cannot be compared, when it has pages but they say nothing (pictures).
    blank: Option<String>,
}

/// Sections when the text has headings ("# …"), else paragraphs; parts that say nothing are left out.
fn text_parts(text: &str, lines: bool) -> Parts {
    let text = js_re!(r"\r\n?").replace_all(text, "\n").into_owned();
    let rows: Vec<&str> = text.split('\n').collect();
    let said = |parts: Vec<String>| -> Vec<String> { parts.iter().map(|p| js_trim(p).to_string()).filter(|p| !words(p).is_empty()).collect() };
    let heading = |row: &str| js_re!(r"^#{1,6}{S}+[^{S}]").is_match(row);
    if rows.iter().filter(|r| heading(r)).count() >= 2 {
        let mut parts: Vec<String> = Vec::new();
        let mut now: Vec<&str> = Vec::new();
        for row in &rows {
            if heading(row) && !now.is_empty() {
                parts.push(now.join("\n"));
                now.clear();
            }
            now.push(row);
        }
        parts.push(now.join("\n"));
        return Parts { unit: "section", parts: said(parts), blank: None };
    }
    if !lines {
        return Parts { unit: "paragraph", parts: said(js_re!(r"\n[ \t]*\n").split(&text).map(str::to_string).collect()), blank: None };
    }
    // A Word file's text has one paragraph on a line; the rows of a table stay together.
    let mut parts: Vec<String> = Vec::new();
    for row in rows {
        match parts.last_mut() {
            Some(last) if row.starts_with('|') && last.starts_with('|') => {
                last.push('\n');
                last.push_str(row);
            }
            _ => parts.push(row.to_string()),
        }
    }
    Parts { unit: "paragraph", parts: said(parts), blank: None }
}

/// The parts of a document, or why it has none to compare.
fn parts_of(pdf: &dyn Pdf, tool_dir: &str, document: &DocumentRow) -> Result<std::result::Result<Parts, String>> {
    let ext = extname(&document.name).to_lowercase();
    if [".pdf", ".pptx", ".xlsx", ".docx"].contains(&ext.as_str()) {
        let Some(pages) = page_texts(pdf, tool_dir, std::slice::from_ref(&document.file))?.remove(&document.file).flatten() else { return Ok(Err(format!("\"{}\" could not be read.", document.name))) };
        let said: usize = pages.iter().map(|p| p.chars().filter(|c| !is_js_space(*c)).map(char::len_utf16).sum::<usize>()).sum();
        let blank = (said < 200).then(|| format!("\"{}\" has no text to compare (its pages are pictures, or it is empty).", document.name));
        if ext == ".docx" || ext == ".xlsx" {
            if let Some(blank) = blank {
                return Ok(Err(blank));
            }
            return Ok(Ok(if ext == ".docx" { text_parts(pages.first().map_or("", String::as_str), true) } else { Parts { unit: "sheet", parts: pages, blank: None } }));
        }
        return Ok(Ok(Parts { unit: if ext == ".pdf" { "page" } else { "slide" }, parts: pages, blank }));
    }
    if !document.text {
        return Ok(Err(format!("\"{}\" is a kind of file whose text the tool does not read (it reads PDF, Word, PowerPoint, Excel and text files).", document.name)));
    }
    if document.size > TEXT_LIMIT {
        return Ok(Err(format!("\"{}\" is too large to compare ({} bytes; the limit for a text file is {TEXT_LIMIT}).", document.name, document.size)));
    }
    let found = text_parts(&String::from_utf8_lossy(&std::fs::read(&document.file)?), false);
    Ok(if found.parts.is_empty() { Err(format!("\"{}\" has no text to compare.", document.name)) } else { Ok(found) })
}

fn spoken(text: &str) -> Vec<&str> {
    text.split(is_js_space).filter(|w| !w.is_empty()).collect()
}

/// The words of `now` against those of `old`, in order: runs that stayed, were taken out, were put in.
pub fn word_changes(old: &str, now: &str) -> Value {
    let a: Vec<&str> = spoken(old).into_iter().take(WORDS).collect();
    let b: Vec<&str> = spoken(now).into_iter().take(WORDS).collect();
    let (n, m) = (a.len(), b.len());
    // The longest run of words both have, from each pair of places on: at most WORDS, so 16 bits hold it.
    let mut table = vec![0u16; (n + 1) * (m + 1)];
    for i in (0..n).rev() {
        for j in (0..m).rev() {
            table[i * (m + 1) + j] = if a[i] == b[j] { table[(i + 1) * (m + 1) + j + 1] + 1 } else { table[(i + 1) * (m + 1) + j].max(table[i * (m + 1) + j + 1]) };
        }
    }
    let mut out: Vec<(&'static str, Vec<&str>)> = Vec::new();
    let mut push = |kind: &'static str, word| match out.last_mut() {
        Some(last) if last.0 == kind => last.1.push(word),
        _ => out.push((kind, vec![word])),
    };
    let (mut i, mut j) = (0, 0);
    while i < n && j < m {
        if a[i] == b[j] {
            push("same", b[j]);
            i += 1;
            j += 1;
        } else if table[(i + 1) * (m + 1) + j] >= table[i * (m + 1) + j + 1] {
            push("removed", a[i]);
            i += 1;
        } else {
            push("added", b[j]);
            j += 1;
        }
    }
    while i < n {
        push("removed", a[i]);
        i += 1;
    }
    while j < m {
        push("added", b[j]);
        j += 1;
    }
    Value::Array(out.iter().map(|(kind, words)| json!({ "kind": kind, "text": words.join(" ") })).collect())
}

/// The parts of a text against the earlier ones. Parts that say exactly the same are paired first, so that a new
/// part which looks like an old one does not take its place; the rest go to the pages' matcher.
fn match_parts(old: &[String], now: &[String], numbered: bool) -> (Vec<PageChange>, Vec<usize>) {
    if numbered {
        return changes(old, now, true);
    }
    let mut free: HashMap<String, VecDeque<usize>> = HashMap::new();
    for (j, part) in old.iter().enumerate() {
        free.entry(squeeze(part)).or_default().push_back(j);
    }
    let mut pages: Vec<Option<PageChange>> = now.iter().enumerate().map(|(i, part)| free.get_mut(&squeeze(part)).and_then(VecDeque::pop_front).map(|j| PageChange { page: i + 1, state: "same", was: Some(j + 1) })).collect();
    let taken: HashSet<usize> = pages.iter().flatten().filter_map(|p| p.was).map(|was| was - 1).collect();
    let old_left: Vec<usize> = (0..old.len()).filter(|j| !taken.contains(j)).collect();
    let now_left: Vec<usize> = (0..now.len()).filter(|i| pages[*i].is_none()).collect();
    let (rest, removed) = changes(&old_left.iter().map(|j| old[*j].clone()).collect::<Vec<_>>(), &now_left.iter().map(|i| now[*i].clone()).collect::<Vec<_>>(), false);
    for (k, p) in rest.iter().enumerate() {
        let i = now_left[k];
        // What says exactly the same was paired above: "same" here is the same words in another order or with
        // other signs ("+5%" and "-5%"), which is a change.
        pages[i] = Some(PageChange { page: i + 1, state: if p.state == "same" { "changed" } else { p.state }, was: p.was.map(|was| old_left[was - 1] + 1) });
    }
    (pages.into_iter().flatten().collect(), removed.iter().map(|n| old_left[n - 1] + 1).collect())
}

fn title_of(part: &str) -> String {
    js_re!(r"^(#{1,6}|[-*•]){S}+").replace(&page_title(part), "").into_owned()
}

fn is_cut(text: &str) -> bool {
    utf16_len(text) > SHOWN || spoken(text).len() > WORDS
}

fn shown(text: &str) -> String {
    utf16_slice(text, 0, SHOWN)
}

/// `document` against `against`, or against the version before it in its line. `wanted` and `gone` name the parts
/// whose text is given: of this version (with what a changed one said before, and the words that changed), and
/// of the earlier one's parts that are not in this one. With `pictures`, the parts named carry pictures of their
/// pages. `pair`: two parts the user wants to see together, whatever the matcher made of them.
#[allow(clippy::too_many_arguments)]
pub fn version_changes(pdf: &dyn Pdf, tool_dir: &str, node: &TreeNode, documents: &[DocumentRow], document: &DocumentRow, against: Option<&DocumentRow>, wanted: &[usize], gone: &[usize], pictures: Option<&Studio>, pair: Option<(usize, usize)>) -> Result<Value> {
    if against.is_some_and(|a| a.file == document.file) {
        return Err(Error::usage(format!("\"{}\" cannot be compared with itself.", document.name)));
    }
    if against.is_none() && document.version.is_none() {
        return Err(Error::usage(format!("\"{}\" is not in a line of versions. Link it ({EXECUTABLE} doc version link) or say what to compare it with: --against <name>", document.name)));
    }
    let previous = document.version.as_ref().and_then(|v| v.previous.clone());
    let before = against.or_else(|| documents.iter().find(|d| Some(&d.file) == previous.as_ref()));
    let place = |d: &DocumentRow| json!({ "name": d.name, "file": d.file, "number": d.version.as_ref().map(|v| v.number), "of": d.version.as_ref().map(|v| v.of), "date": if d.sent.is_null() { json!(d.modified) } else { d.sent.clone() } });
    let mut answer = Map::new();
    answer.insert("node".into(), json!(node.path));
    answer.insert("document".into(), place(document));
    answer.insert("against".into(), before.map_or(Value::Null, place));
    let with = |answer: &Map<String, Value>, more: Value| -> Value {
        let mut out = answer.clone();
        for (key, value) in more.as_object().expect("an object") {
            out.insert(key.clone(), value.clone());
        }
        Value::Object(out)
    };
    let not = |reason: &str| with(&answer, json!({ "compared": false, "reason": reason, "unit": null, "parts": 0, "same": 0, "changed": 0, "added": 0, "noText": 0, "note": null, "paged": false, "pair": null, "removed": [], "pages": [] }));
    let Some(before) = before else { return Ok(not(&format!("\"{}\" is the first version of its line: there is nothing before it.", document.name))) };

    let now = match parts_of(pdf, tool_dir, document)? {
        Ok(parts) => parts,
        Err(reason) => return Ok(not(&reason)),
    };
    let old = match parts_of(pdf, tool_dir, before)? {
        Ok(parts) => parts,
        Err(reason) => return Ok(not(&reason)),
    };
    for (d, p) in [(document, &now), (before, &old)] {
        if p.parts.len() > PART_LIMIT {
            return Ok(not(&format!("\"{}\" has too many {}s to compare ({}; the limit is {PART_LIMIT}).", d.name, p.unit, p.parts.len())));
        }
    }

    // Only pages and slides carry their own number ("12 of 40"), which the matcher lets differ.
    let numbered = now.unit == "page" || now.unit == "slide";
    let paged = |p: &Parts| p.unit == "page" || p.unit == "slide";

    // Pictures of the pages named, to see what the text does not tell: only where a part is a page of the file,
    // on both sides. They are drawn as `file pictures` draws them and kept in the tool's folder.
    let drawn = |d: &DocumentRow, pages: &[usize]| -> Result<HashMap<usize, String>> {
        let mut out = HashMap::new();
        let Some(studio) = pictures.filter(|_| !pages.is_empty()) else { return Ok(out) };
        let mut unique: Vec<usize> = Vec::new();
        for n in pages {
            if !unique.contains(n) {
                unique.push(*n);
            }
        }
        let made = page_pictures(studio, node, &d.file, &unique, false, false, None)?;
        for row in made["pictures"].as_array().into_iter().flatten() {
            if let (Some(n), Some(file)) = (row.get("page").or(row.get("slide")).and_then(Value::as_u64), row["file"].as_str()) {
                out.insert(n as usize, file.to_string());
            }
        }
        Ok(out)
    };
    let paired = || -> Result<Value> {
        let Some((n, m)) = pair else { return Ok(Value::Null) };
        if n < 1 || n > now.parts.len() {
            return Err(Error::usage(format!("\"{}\" has {} {}(s); there is no {n}.", document.name, now.parts.len(), now.unit)));
        }
        if m < 1 || m > old.parts.len() {
            return Err(Error::usage(format!("\"{}\" has {} {}(s); there is no {m}.", before.name, old.parts.len(), old.unit)));
        }
        let (text, was) = (&now.parts[n - 1], &old.parts[m - 1]);
        let can = pictures.is_some() && paged(&now) && paged(&old);
        let picture = if can { drawn(document, &[n])?.remove(&n) } else { None };
        let picture_before = if can { drawn(before, &[m])?.remove(&m) } else { None };
        let mut out = json!({ "page": n, "was": m, "title": title_of(text), "wasTitle": title_of(was), "text": shown(text), "before": shown(was), "cut": is_cut(text) || is_cut(was), "words": word_changes(&shown(was), &shown(text)) });
        if let Some(picture) = picture {
            out["picture"] = json!(picture);
        }
        if let Some(picture) = picture_before {
            out["pictureBefore"] = json!(picture);
        }
        Ok(out)
    };

    // Pages that say nothing cannot be matched. Where both files have pages they are given side by side by their
    // number, for the eye: "compared" stays false and no page is called the same.
    if let Some(blank) = now.blank.as_ref().or(old.blank.as_ref()) {
        if !paged(&now) || !paged(&old) {
            return Ok(not(blank));
        }
        let mine: Vec<usize> = wanted.iter().copied().filter(|n| *n <= now.parts.len()).collect();
        let pictures_now = drawn(document, &mine)?;
        let pictures_old = drawn(before, &mine.iter().copied().filter(|n| *n <= old.parts.len()).collect::<Vec<_>>())?;
        let mut out = not(&format!("{blank} The pages are shown side by side by their number; none was compared."));
        out["unit"] = json!(now.unit);
        out["parts"] = json!(now.parts.len());
        out["noText"] = json!(now.parts.len());
        out["paged"] = json!(true);
        out["pair"] = paired()?;
        out["pages"] = Value::Array(
            (1..=now.parts.len())
                .map(|n| {
                    let mut page = json!({ "page": n, "title": "", "state": "unknown", "was": if n <= old.parts.len() { json!(n) } else { Value::Null }, "empty": true });
                    if let Some(picture) = pictures_now.get(&n) {
                        page["picture"] = json!(picture);
                    }
                    if let Some(picture) = pictures_old.get(&n) {
                        page["pictureBefore"] = json!(picture);
                    }
                    page
                })
                .collect(),
        );
        return Ok(out);
    }

    let (found, removed) = match_parts(&old.parts, &now.parts, numbered);
    let listed: Vec<&PageChange> = found.iter().filter(|p| wanted.contains(&p.page)).collect();
    let can_draw = pictures.is_some() && paged(&now) && paged(&old);
    let pictures_now = if can_draw { drawn(document, &listed.iter().map(|p| p.page).collect::<Vec<_>>())? } else { HashMap::new() };
    let pictures_old = if can_draw { drawn(before, &listed.iter().filter_map(|p| p.was).chain(removed.iter().copied().filter(|n| gone.contains(n))).collect::<Vec<_>>())? } else { HashMap::new() };
    // A part without words (a picture, a chart) cannot be compared: it is told apart and counted in none.
    let wordless = |part: Option<&String>| words(part.map_or("", String::as_str)).is_empty();
    let count = |state: &str| found.iter().enumerate().filter(|(i, p)| p.state == state && !wordless(now.parts.get(*i))).count();
    let kind = |name: &str| extname(name).to_lowercase();
    let or_none = |name: &str| if extname(name).is_empty() { "no extension".to_string() } else { extname(name).to_string() };
    let notes: Vec<String> = [
        if kind(&document.name) != kind(&before.name) { format!("The two are files of different kinds ({}, {}): their text is read in different ways, so some differences may not be changes.", or_none(&before.name), or_none(&document.name)) } else { String::new() },
        if now.unit == "sheet" { format!("Only the first {SHEET_ROWS} rows of a sheet are read.") } else { String::new() },
    ]
    .into_iter()
    .filter(|note| !note.is_empty())
    .collect();
    let (same, changed, added) = (count("same"), count("changed"), count("new"));
    let no_text = now.parts.iter().filter(|p| wordless(Some(p))).count();
    let pair = paired()?;
    let removed_rows: Vec<Value> = removed
        .iter()
        .filter(|n| !wordless(old.parts.get(**n - 1)))
        .map(|n| {
            let text = old.parts.get(n - 1).map_or("", String::as_str);
            let mut row = json!({ "page": n, "title": title_of(text) });
            if gone.contains(n) {
                row["text"] = json!(shown(text));
                row["cut"] = json!(is_cut(text));
                if let Some(picture) = pictures_old.get(n) {
                    row["picture"] = json!(picture);
                }
            }
            row
        })
        .collect();
    let page_rows: Vec<Value> = found
        .iter()
        .enumerate()
        .map(|(i, p)| {
            let text = now.parts.get(i).map_or("", String::as_str);
            let was: Option<&str> = match (p.state, p.was) {
                ("changed", Some(was)) => Some(old.parts.get(was - 1).map_or("", String::as_str)),
                _ => None,
            };
            let mut row = json!({ "page": p.page, "title": title_of(text), "state": p.state, "was": p.was, "empty": wordless(now.parts.get(i)) });
            if wanted.contains(&p.page) {
                row["text"] = json!(shown(text));
                row["cut"] = json!(is_cut(text) || was.is_some_and(is_cut));
                if let Some(was) = was {
                    row["before"] = json!(shown(was));
                    row["words"] = word_changes(&shown(was), &shown(text));
                }
                if let Some(picture) = pictures_now.get(&p.page) {
                    row["picture"] = json!(picture);
                }
                if let Some(picture) = p.was.and_then(|was| pictures_old.get(&was)) {
                    row["pictureBefore"] = json!(picture);
                }
            }
            row
        })
        .collect();
    Ok(with(
        &answer,
        json!({
            "compared": true,
            "reason": null,
            "unit": now.unit,
            "parts": now.parts.len(),
            "same": same,
            "changed": changed,
            "added": added,
            "noText": no_text,
            "note": if notes.is_empty() { Value::Null } else { json!(notes.join(" ")) },
            // Whether pages can be shown as pictures: both files have pages.
            "paged": paged(&now) && paged(&old),
            "pair": pair,
            "removed": removed_rows,
            "pages": page_rows,
        }),
    ))
}
