//! Port of src/story.ts: the story of a node (`story sources/save/show/clear/page`): what happened in it from
//! its first email to its last, told in chapters, each over a period of days. The text is written by whoever
//! reads the emails and the documents (the assistant); the tool keeps it, checks it and shows it.
//!
//! - Kept in the node: `<node>/_story/story.json` (a `_` folder, the tree's own: not a file or a document of it).
//! - A chapter's text is Markdown with references `[[email:<key>|words]]`, `[[file:<email key>/<attachment
//!   name>|words]]`, `[[version:<version id>|words]]` and `[[doc:<document name>|words]]`. They name what they
//!   point to by what does not change (an email's key, an attachment's name in its email, a version's id), never
//!   by a path; where each leads is found again every time the story is shown, so a moved or renamed thing is
//!   still reached and one that is gone is said to be gone.
//! - `story save` keeps one chapter at a time (a new one, or in the place of the one with the same id). A
//!   reference to something the node does not have is refused, by name.
//! - Two languages: English ("en") and Greek ("el"). The language the story was written in is its original; a
//!   chapter can also hold its text in the other one (`translations`), saved the same way with "language", under
//!   the same id. Days, coverage and the place among the chapters are the original's.
//! - Coverage is counted by the tool, not taken from the writer.

use crate::documents::read_documents;
use crate::emails::{EmailEntry, attachments_of, email_own_text, read_emails};
use crate::errors::{Error, Result};
use crate::json::{read_object, write_json};
use crate::paths::{exists, join, join_all, join_tidy};
use crate::settings::{js_string, truthy};
use crate::store::{Cx, TreeNode, to_trash};
use crate::text::{compare, js_re, js_trim, norm, utf16_len, utf16_slice};
use crate::workstreams::{VersionView, Workstreams};
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};
use worktrail_contract::Object;

pub const STORY_DIR: &str = "_story";
pub const STORY_FILE: &str = "story.json";

/// How much of one email's own text `story sources --text` gives; the rest is read with `email show`.
pub const SOURCE_TEXT: usize = 3000;
const CHAPTER_TEXT: usize = 60_000;

pub const LANGUAGES: [&str; 2] = ["en", "el"];

/// Greek when a good part of its letters are Greek, else English: for a story kept before its language was
/// recorded.
pub fn language_of(text: &str) -> &'static str {
    let greek = text.chars().filter(|c| matches!(c, '\u{370}'..='\u{3ff}' | '\u{1f00}'..='\u{1fff}')).count();
    let latin = text.chars().filter(char::is_ascii_alphabetic).count();
    if greek as f64 > latin as f64 * 0.5 { "el" } else { "en" }
}

fn chapters_of(story: &Object) -> Vec<&Object> {
    story.get("chapters").and_then(Value::as_array).map(|all| all.iter().filter_map(Value::as_object).collect()).unwrap_or_default()
}

fn word<'a>(object: &'a Object, key: &str) -> &'a str {
    object.get(key).and_then(Value::as_str).unwrap_or("")
}

/// A key's value when it is there and not null (what upstream's `??` lets through).
fn given<'a>(object: &'a Object, key: &str) -> Option<&'a Value> {
    object.get(key).filter(|v| !v.is_null())
}

fn original_of(story: &Object) -> String {
    match given(story, "language") {
        Some(language) => js_string(Some(language)),
        None => language_of(&chapters_of(story).iter().map(|c| word(c, "text")).collect::<Vec<_>>().join(" ")).to_string(),
    }
}

fn is_day(value: Option<&Value>) -> bool {
    value.and_then(Value::as_str).is_some_and(|day| js_re!(r"^[0-9]{4}-[0-9][0-9]-[0-9][0-9]$").is_match(day) && day.parse::<jiff::civil::Date>().is_ok())
}

fn who(p: Option<&Value>) -> Option<String> {
    let p = p.filter(|p| truthy(p))?;
    ["name", "address"].iter().find_map(|key| p.get(*key).filter(|v| truthy(v)).map(|v| js_string(Some(v))))
}

fn story_file(node: &TreeNode) -> String {
    join_all(&node.dir, &[STORY_DIR, STORY_FILE])
}

pub fn read_story(node: &TreeNode) -> Result<Option<Object>> {
    let file = story_file(node);
    if exists(&file) { read_object(&file).map(Some) } else { Ok(None) }
}

struct Document {
    name: String,
    file: String,
    date: String,
    archived: bool,
}

/// What references are checked against: the node's emails, versions and documents, as they are now.
struct Ground<'a> {
    /// By key, each key once, in the order the emails are read.
    emails: Vec<EmailEntry>,
    versions: &'a [VersionView],
    documents: Vec<Document>,
    /// The document each version is a version of: the id of the first version of its line of revisions.
    lines: HashMap<String, String>,
}

fn key_of(entry: &EmailEntry) -> &str {
    word(&entry.email, "key")
}

impl Ground<'_> {
    fn email(&self, key: &str) -> Option<&EmailEntry> {
        self.emails.iter().find(|e| key_of(e) == key)
    }
}

/// Versions joined by strong links are one document; its id is its earliest version's. Strong is what the
/// workstreams call one: a revision (alike in text and in name), or a version built from another under a
/// different name that shares half of its text or more with it: the same document renamed. A version that only
/// takes a part of another's text (a weak "built" link) or pages from a second source ("draws") is another
/// document.
fn document_lines(versions: &[VersionView]) -> HashMap<String, String> {
    let mut root: HashMap<&str, &str> = versions.iter().map(|v| (v.id.as_str(), v.id.as_str())).collect();
    fn top<'a>(root: &HashMap<&'a str, &'a str>, id: &'a str) -> &'a str {
        let mut at = id;
        while root[at] != at {
            at = root[at];
        }
        at
    }
    for v in versions {
        for l in &v.links {
            if l.strong && root.contains_key(l.from.as_str()) {
                let (a, b) = (top(&root, &v.id), top(&root, &l.from));
                root.insert(a, b);
            }
        }
    }
    let mut first: HashMap<&str, &VersionView> = HashMap::new();
    for v in versions {
        let head = first.get(top(&root, &v.id));
        if head.is_none_or(|head| v.first < head.first || (v.first == head.first && v.id < head.id)) {
            first.insert(top(&root, &v.id), v);
        }
    }
    versions.iter().map(|v| (v.id.clone(), first[top(&root, &v.id)].id.clone())).collect()
}

fn ground<'a>(node: &TreeNode, found: Option<&'a Workstreams>) -> Result<Ground<'a>> {
    let versions: &[VersionView] = found.map_or(&[], |f| f.versions.as_slice());
    let mut emails: Vec<EmailEntry> = Vec::new();
    for entry in read_emails(node)? {
        // A key met again takes the place of the first one, where that stood.
        match emails.iter().position(|e| key_of(e) == key_of(&entry)) {
            Some(at) => emails[at] = entry,
            None => emails.push(entry),
        }
    }
    let documents = read_documents(node)?.into_iter().map(|d| Document { date: d.sent.as_str().map(str::to_string).unwrap_or(d.modified), name: d.name, file: d.file, archived: d.archived }).collect();
    Ok(Ground { emails, versions, lines: document_lines(versions), documents })
}

/// The references of a text, each once, in the order they are met: (as written without the words, kind, target).
pub fn references_of(text: &str) -> Vec<(String, String, String)> {
    let mut out: Vec<(String, String, String)> = Vec::new();
    // Upstream's /\[\[(email|file|version|doc):([^\]|]+?)(?:\|([^\]]*))?\]\]/g.
    for m in js_re!(r"\[\[(email|file|version|doc):([^\]|]+?)(?:\|([^\]]*))?\]\]").captures_iter(text) {
        let (kind, target) = (m[1].to_string(), js_trim(&m[2]).to_string());
        let reference = format!("{kind}:{target}");
        if !out.iter().any(|(r, _, _)| *r == reference) {
            out.push((reference, kind, target));
        }
    }
    out
}

/// Where a reference leads.
struct Reference {
    reference: String,
    kind: String,
    missing: bool,
    title: Value,
    date: Option<Value>,
    from: Option<String>,
    email: Option<String>,
    file: Option<String>,
    version: Option<String>,
    document: Option<bool>,
    archived: Option<bool>,
    document_archived: Option<bool>,
    hidden: Option<bool>,
    line: Option<String>,
}

impl Reference {
    fn json(&self) -> Value {
        let mut out = Object::new();
        out.insert("ref".into(), json!(self.reference));
        out.insert("kind".into(), json!(self.kind));
        out.insert("missing".into(), json!(self.missing));
        out.insert("title".into(), self.title.clone());
        // A time the email does not hold at all is left out, as upstream's answer leaves it.
        if let Some(date) = &self.date {
            out.insert("date".into(), date.clone());
        }
        out.insert("from".into(), json!(self.from));
        out.insert("email".into(), json!(self.email));
        out.insert("file".into(), json!(self.file));
        out.insert("version".into(), json!(self.version));
        out.insert("document".into(), json!(self.document));
        out.insert("archived".into(), json!(self.archived));
        out.insert("documentArchived".into(), json!(self.document_archived));
        out.insert("hidden".into(), json!(self.hidden));
        out.insert("line".into(), json!(self.line));
        Value::Object(out)
    }
}

fn is_true(value: Option<&Value>) -> bool {
    value == Some(&Value::Bool(true))
}

/// Where a reference leads now; none when the node has nothing by that name.
fn resolve(g: &Ground, kind: &str, target: &str) -> Option<Reference> {
    let reference = format!("{kind}:{target}");
    let blank = |title: Value| Reference { reference: reference.clone(), kind: kind.to_string(), missing: false, title, date: None, from: None, email: None, file: None, version: None, document: None, archived: None, document_archived: None, hidden: None, line: None };
    match kind {
        "email" => {
            let entry = g.email(target)?;
            Some(Reference { date: entry.email.get("sent").cloned(), from: who(entry.email.get("from")), email: Some(target.to_string()), ..blank(entry.email.get("subject").cloned().unwrap_or(Value::Null)) })
        }
        "file" => {
            let slash = target.find('/').filter(|at| *at >= 1)?;
            let entry = g.email(&target[..slash])?;
            let name = norm(&target[slash + 1..]);
            let attachment = attachments_of(&entry.email).iter().find(|a| norm(a.get("name").and_then(Value::as_str).unwrap_or("")) == name)?;
            let file = attachment.get("file").and_then(Value::as_str).filter(|f| !f.is_empty()).map(|f| join_tidy(&entry.dir, f)).filter(|f| exists(f));
            let version = file.as_ref().and_then(|file| g.versions.iter().find(|v| v.sightings.iter().any(|s| s.file == *file)));
            Some(Reference {
                missing: file.is_none(),
                date: entry.email.get("sent").cloned(),
                from: who(entry.email.get("from")),
                email: Some(key_of(entry).to_string()),
                version: version.map(|v| v.id.clone()),
                document: file.as_ref().map(|_| is_true(attachment.get("document"))),
                archived: file.as_ref().map(|_| is_true(attachment.get("archived"))),
                document_archived: file.as_ref().and_then(|file| g.documents.iter().find(|d| d.file == *file)).map(|d| d.archived),
                hidden: version.map(|v| v.hidden),
                line: version.and_then(|v| g.lines.get(&v.id).cloned()),
                file,
                ..blank(attachment.get("name").cloned().unwrap_or(Value::Null))
            })
        }
        "version" => {
            let version = g.versions.iter().find(|v| utf16_len(target) >= 4 && (v.id == target || v.id.starts_with(target)))?;
            let sighting = version.sightings.iter().rev().find(|s| exists(&s.file));
            Some(Reference {
                date: Some(json!(version.first)),
                from: version.sightings.first().and_then(|s| s.from.clone()),
                email: sighting.and_then(|s| s.email.clone()),
                file: sighting.map(|s| s.file.clone()),
                version: Some(version.id.clone()),
                hidden: Some(version.hidden),
                line: g.lines.get(&version.id).cloned(),
                ..blank(json!(version.name))
            })
        }
        _ => {
            let name = norm(target);
            let document = g.documents.iter().find(|d| norm(&d.name) == name)?;
            let made = g.versions.iter().find(|v| v.sightings.iter().any(|s| s.file == document.file));
            Some(Reference {
                date: Some(json!(document.date)),
                file: Some(document.file.clone()),
                version: made.map(|v| v.id.clone()),
                document_archived: Some(document.archived),
                hidden: made.map(|v| v.hidden),
                line: made.and_then(|v| g.lines.get(&v.id).cloned()),
                ..blank(json!(document.name))
            })
        }
    }
}

fn gone(reference: &str, kind: &str, target: &str) -> Reference {
    let title = if kind == "file" { target.find('/').map_or(target, |at| &target[at + 1..]) } else { target };
    Reference { reference: reference.to_string(), kind: kind.to_string(), missing: true, title: json!(title), date: Some(Value::Null), from: None, email: None, file: None, version: None, document: None, archived: None, document_archived: None, hidden: None, line: None }
}

/// The emails a chapter's text leans on: those it names, those whose files it names, those its versions came
/// with.
fn cited_emails(g: &Ground, text: &str, out: &mut HashSet<String>) {
    for (_, kind, target) in references_of(text) {
        let Some(found) = resolve(g, &kind, &target) else { continue };
        if let Some(email) = found.email.filter(|e| !e.is_empty()) {
            out.insert(email);
        }
        if kind == "version"
            && let Some(version) = g.versions.iter().find(|v| Some(&v.id) == found.version.as_ref()) {
                out.extend(version.sightings.iter().filter_map(|s| s.email.clone()).filter(|e| !e.is_empty()));
            }
    }
}

fn sent_of(entry: &EmailEntry) -> &str {
    word(&entry.email, "sent")
}

fn day_of(entry: &EmailEntry) -> Option<String> {
    Some(sent_of(entry)).filter(|sent| !sent.is_empty()).map(|sent| utf16_slice(sent, 0, 10))
}

fn inside(chapter: &Object, day: Option<&str>) -> bool {
    day.is_some_and(|day| word(chapter, "from") <= day && day <= word(chapter, "to"))
}

fn by_days(a: &Object, b: &Object) -> std::cmp::Ordering {
    compare(word(a, "from"), word(b, "from")).then_with(|| compare(word(a, "to"), word(b, "to")))
}

/// A key's value copied when the object holds it: what is not there is left out, as upstream's answer leaves it.
fn copy(out: &mut Object, from: &Object, key: &str) {
    if let Some(value) = from.get(key) {
        out.insert(key.to_string(), value.clone());
    }
}

/// The story with every reference found again, and how much of the node's mail it covers.
pub fn show_story(node: &TreeNode, found: Option<&Workstreams>, language: Option<&str>) -> Result<Value> {
    let story = read_story(node)?;
    let all_chapters: Vec<&Object> = story.as_ref().map(chapters_of).unwrap_or_default();
    let original: Option<String> = match &story {
        Some(story) if !all_chapters.is_empty() => Some(original_of(story)),
        Some(story) => given(story, "language").map(|l| js_string(Some(l))),
        None => None,
    };
    let shown: Option<String> = language.map(str::to_string).or_else(|| original.clone());
    let other: Option<&str> = shown.as_deref().filter(|s| Some(*s) != original.as_deref());
    let translations = |of: &Object, language: &str| -> Option<Object> { of.get("translations").filter(|t| !t.is_null())?.get(language).filter(|t| !t.is_null())?.as_object().cloned() };
    let said = other.and_then(|other| story.as_ref().and_then(|s| translations(s, other)));
    let g = ground(node, found)?;
    let mut chapters = all_chapters.clone();
    chapters.sort_by(|a, b| by_days(a, b));
    let mut cited: HashSet<String> = HashSet::new();
    for c in &chapters {
        cited_emails(&g, word(c, "text"), &mut cited);
    }
    let through: Option<&str> = chapters.iter().fold(None, |last: Option<&str>, c| if last.is_none_or(|last| word(c, "to") > last) { Some(word(c, "to")) } else { last });
    let mut pointed: Vec<String> = Vec::new();
    let mut told: Vec<Value> = Vec::new();
    for c in &chapters {
        let mine: Vec<&EmailEntry> = g.emails.iter().filter(|e| inside(c, day_of(e).as_deref())).collect();
        let mut uncited: Vec<&EmailEntry> = mine.iter().copied().filter(|e| !cited.contains(key_of(e))).collect();
        uncited.sort_by(|a, b| compare(sent_of(a), sent_of(b)));
        let mine_in = other.and_then(|other| translations(c, other));
        let text = mine_in.as_ref().and_then(|m| given(m, "text")).map(|t| js_string(Some(t))).unwrap_or_else(|| word(c, "text").to_string());
        let references: Vec<Reference> = references_of(&text).into_iter().map(|(r, kind, target)| resolve(&g, &kind, &target).unwrap_or_else(|| gone(&r, &kind, &target))).collect();
        for r in &references {
            if let Some(version) = r.version.as_ref().filter(|_| !r.missing)
                && !pointed.contains(version) {
                    pointed.push(version.clone());
                }
        }
        let mut row = Object::new();
        for (key, value) in c.iter() {
            if key != "translations" {
                row.insert(key.clone(), value.clone());
            }
        }
        if let Some(title) = mine_in.as_ref().and_then(|m| given(m, "title")) {
            row.insert("title".into(), title.clone());
        }
        row.insert("title".into(), row.get("title").cloned().unwrap_or(Value::Null));
        row.insert("text".into(), json!(text));
        row.insert("translated".into(), json!(other.is_none() || mine_in.is_some()));
        row.insert("stale".into(), json!(mine_in.as_ref().is_some_and(|m| word(m, "saved") < word(c, "saved"))));
        row.insert("references".into(), references.iter().map(Reference::json).collect());
        row.insert("emails".into(), json!(mine.len()));
        row.insert("cited".into(), json!(mine.len() - uncited.len()));
        row.insert(
            "uncited".into(),
            uncited
                .iter()
                .map(|e| {
                    let mut row = Object::new();
                    row.insert("key".into(), json!(key_of(e)));
                    copy(&mut row, &e.email, "subject");
                    copy(&mut row, &e.email, "sent");
                    row.insert("from".into(), json!(who(e.email.get("from"))));
                    row.insert("hidden".into(), json!(is_true(e.email.get("hidden"))));
                    Value::Object(row)
                })
                .collect(),
        );
        told.push(Value::Object(row));
    }
    let mut line_ids: Vec<&String> = Vec::new();
    for id in &pointed {
        if let Some(line) = g.lines.get(id)
            && !line_ids.contains(&line) {
                line_ids.push(line);
            }
    }
    let mut lines: Vec<(String, String, Value)> = Vec::new();
    for id in line_ids {
        let mut own: Vec<&VersionView> = g.versions.iter().filter(|v| g.lines.get(&v.id) == Some(id)).collect();
        own.sort_by(|a, b| compare(&a.first, &b.first).then_with(|| compare(&a.id, &b.id)));
        if own.len() > 1 {
            let versions: Vec<Value> = own.iter().map(|v| json!({ "id": v.id, "name": v.name, "label": v.label, "first": v.first, "cited": pointed.contains(&v.id) })).collect();
            lines.push((own[0].first.clone(), id.clone(), json!({ "id": id, "name": own[own.len() - 1].name, "versions": versions })));
        }
    }
    lines.sort_by(|a, b| compare(&a.0, &b.0).then_with(|| compare(&a.1, &b.1)));
    let has = |of: &Object, language: &str| of.get("translations").filter(|t| !t.is_null()).and_then(|t| t.get(language)).is_some();
    let languages: Vec<String> = match &original {
        None => Vec::new(),
        Some(original) => std::iter::once(original.clone())
            .chain(LANGUAGES.iter().filter(|l| **l != original && (story.as_ref().is_some_and(|s| has(s, l)) || chapters.iter().any(|c| has(c, l)))).map(|l| l.to_string()))
            .collect(),
    };
    let first_of = |key: &str| said.as_ref().and_then(|s| given(s, key)).or_else(|| story.as_ref().and_then(|s| given(s, key))).cloned().unwrap_or(Value::Null);
    Ok(json!({
        "node": node.path,
        "written": story.is_some() && !chapters.is_empty(),
        "title": first_of("title"),
        "summary": first_of("summary"),
        "saved": story.as_ref().and_then(|s| given(s, "saved")).cloned().unwrap_or(Value::Null),
        "language": shown,
        "original": original,
        "languages": languages,
        "untranslated": other.map_or(0, |other| chapters.iter().filter(|c| !has(c, other)).count()),
        "chapters": told,
        "lines": lines.into_iter().map(|(_, _, line)| line).collect::<Vec<_>>(),
        "coverage": {
            "emails": g.emails.len(),
            "cited": g.emails.iter().filter(|e| cited.contains(key_of(e))).count(),
            "outside": g.emails.iter().filter(|e| day_of(e).is_some() && !chapters.iter().any(|c| inside(c, day_of(e).as_deref()))).count(),
            "after": through.map_or(0, |through| g.emails.iter().filter(|e| day_of(e).unwrap_or_default().as_str() > through).count()),
            "undated": g.emails.iter().filter(|e| day_of(e).is_none()).count(),
            "through": through,
        },
    }))
}

/// Keeps one chapter (new, or in the place of the one with its id), the story's title and summary, and takes out
/// the chapters named in "remove". Every reference of the chapter must lead to something the node has.
pub fn save_story(cx: &Cx, node: &TreeNode, found: Option<&Workstreams>, given_input: &Value) -> Result<Value> {
    let bad = |why: String| Error::usage(format!("story save: {why}"));
    let Some(input) = given_input.as_object() else {
        return Err(bad("the file holds a JSON object {\"language\", \"title\", \"summary\", \"chapter\": {id, title, from, to, text}, \"remove\": [ids]}".to_string()));
    };
    if input.get("language").is_some_and(|l| !l.as_str().is_some_and(|l| LANGUAGES.contains(&l))) {
        return Err(bad(format!("\"language\" is one of: {}", LANGUAGES.join(", "))));
    }
    for key in ["title", "summary"] {
        if input.get(key).is_some_and(|v| !v.is_string()) {
            return Err(bad(format!("\"{key}\" is text")));
        }
    }
    if !["title", "summary", "chapter", "remove"].iter().any(|key| input.contains_key(*key)) {
        return Err(bad("give \"chapter\", \"title\", \"summary\" or \"remove\"".to_string()));
    }
    let mut story = match read_story(node)? {
        Some(story) => story,
        None => {
            let mut story = Object::new();
            story.insert("chapters".into(), json!([]));
            story.insert("saved".into(), json!(cx.now()));
            story
        }
    };
    let stamp = cx.now();
    let said_language = input.get("language").and_then(Value::as_str);
    // The first thing kept says what language the story is in; after that, the other language is a translation.
    if !story.contains_key("language") {
        let first = if !chapters_of(&story).is_empty() {
            Some(original_of(&story))
        } else {
            said_language.map(str::to_string).or_else(|| input.get("chapter").and_then(|c| c.get("text")).and_then(Value::as_str).map(|text| language_of(text).to_string()))
        };
        if let Some(first) = first {
            story.insert("language".into(), json!(first));
        }
    }
    let story_language: Option<String> = story.get("language").map(|l| js_string(Some(l)));
    let language: Option<String> = said_language.map(str::to_string).or_else(|| story_language.clone().filter(|_| !story.get("language").is_some_and(Value::is_null)));
    let translating = matches!((&language, &story_language), (Some(a), Some(b)) if a != b);
    let mut list: Vec<Value> = story.get("chapters").and_then(Value::as_array).cloned().unwrap_or_default();
    let id_of = |c: &Value| c.get("id").and_then(Value::as_str).map(str::to_string);
    let mut kept: Option<String> = None;
    let mut replaced = false;
    let mut references = 0usize;
    if let Some(chapter) = input.get("chapter") {
        let Some(c) = chapter.as_object() else {
            return Err(bad("\"chapter\" is an object {id, title, from, to, text}".to_string()));
        };
        let Some(id) = c.get("id").and_then(Value::as_str).filter(|id| js_re!(r"^[a-z0-9][a-z0-9-]{0,39}$").is_match(id)) else {
            return Err(bad("chapter.id is a short name in small letters, digits and \"-\"".to_string()));
        };
        let Some(title) = c.get("title").and_then(Value::as_str).map(js_trim).filter(|t| !t.is_empty()) else {
            return Err(bad("chapter.title is the chapter's title".to_string()));
        };
        let first = list.iter().position(|x| id_of(x).as_deref() == Some(id));
        if translating && first.is_none() {
            let ids = list.iter().filter_map(id_of).collect::<Vec<_>>().join(", ");
            return Err(bad(format!(
                "the story has no chapter \"{id}\" to give in \"{}\": a translation is saved under the id of the chapter it translates ({})",
                language.as_deref().unwrap_or(""),
                if ids.is_empty() { "none yet" } else { &ids }
            )));
        }
        if !translating {
            if !is_day(c.get("from")) || !is_day(c.get("to")) {
                return Err(bad("chapter.from and chapter.to are the first and the last day it tells of, as yyyy-MM-dd".to_string()));
            }
            if word(c, "from") > word(c, "to") {
                return Err(bad("chapter.from is not after chapter.to".to_string()));
            }
        }
        let Some(text) = c.get("text").and_then(Value::as_str).map(js_trim).filter(|t| !t.is_empty()) else {
            return Err(bad("chapter.text is the chapter's text (Markdown)".to_string()));
        };
        if utf16_len(text) > CHAPTER_TEXT {
            return Err(bad(format!("chapter.text is {} characters; a chapter holds up to {CHAPTER_TEXT}: tell the period in two chapters", utf16_len(text))));
        }
        let g = ground(node, found)?;
        let listed = references_of(text);
        let unknown: Vec<String> = listed.iter().filter(|(_, kind, target)| resolve(&g, kind, target).is_none()).map(|(r, _, _)| format!("[[{r}]]")).collect();
        references = listed.len();
        if !unknown.is_empty() {
            return Err(bad(format!(
                "\"{}\" has nothing for {}. An email is named by its key, a file as <email key>/<attachment name>, a version by its id, a document by its name (see: story sources)",
                node.path,
                unknown.join(", ")
            )));
        }
        match first.filter(|_| translating) {
            Some(at) => {
                // The chapter in the other language: its days and its place stay the original's.
                let language = language.clone().unwrap_or_default();
                let first = list[at].as_object_mut().ok_or_else(|| Error::internal("a chapter of the story is not an object"))?;
                let mut all = first.get("translations").and_then(Value::as_object).cloned().unwrap_or_default();
                replaced = all.contains_key(&language);
                all.insert(language, json!({ "title": title, "text": text, "saved": stamp }));
                first.insert("translations".into(), Value::Object(all));
            }
            None => {
                let mut chapter = Object::new();
                chapter.insert("id".into(), json!(id));
                chapter.insert("title".into(), json!(title));
                chapter.insert("from".into(), c.get("from").cloned().unwrap_or(Value::Null));
                chapter.insert("to".into(), c.get("to").cloned().unwrap_or(Value::Null));
                chapter.insert("text".into(), json!(text));
                chapter.insert("saved".into(), json!(stamp));
                if let Some(translations) = first.and_then(|at| list[at].get("translations")).filter(|t| truthy(t)) {
                    chapter.insert("translations".into(), translations.clone());
                }
                replaced = first.is_some();
                match first {
                    Some(at) => list[at] = Value::Object(chapter),
                    None => list.push(Value::Object(chapter)),
                }
            }
        }
        kept = Some(id.to_string());
    }
    let mut removed: Vec<String> = Vec::new();
    if let Some(remove) = input.get("remove") {
        let wanted: Option<Vec<String>> = remove.as_array().and_then(|all| all.iter().map(|id| id.as_str().map(str::to_string)).collect());
        let Some(wanted) = wanted else {
            return Err(bad("\"remove\" is a list of chapter ids".to_string()));
        };
        let missing: Vec<String> = wanted.iter().filter(|id| !list.iter().any(|c| id_of(c).as_ref() == Some(*id))).map(|m| format!("\"{m}\"")).collect();
        if !missing.is_empty() {
            return Err(bad(format!("the story has no chapter {}", missing.join(", "))));
        }
        if let Some(kept) = kept.as_ref().filter(|kept| wanted.contains(kept)) {
            return Err(bad(format!("chapter \"{kept}\" is both given and removed")));
        }
        list.retain(|c| !id_of(c).is_some_and(|id| wanted.contains(&id)));
        removed = wanted;
    }
    let title = input.get("title").and_then(Value::as_str).map(js_trim);
    let summary = input.get("summary").and_then(Value::as_str).map(js_trim);
    if translating {
        let language = language.clone().unwrap_or_default();
        let mut all = story.get("translations").and_then(Value::as_object).cloned().unwrap_or_default();
        let mut mine = all.get(&language).and_then(Value::as_object).cloned().unwrap_or_default();
        for (key, value) in [("title", title), ("summary", summary)] {
            if let Some(value) = value {
                mine.insert(key.to_string(), json!(value));
            }
        }
        if title.is_some() || summary.is_some() {
            all.insert(language, Value::Object(mine));
            story.insert("translations".into(), Value::Object(all));
        }
    } else {
        for (key, value) in [("title", title), ("summary", summary)] {
            match value {
                Some("") => {
                    story.shift_remove(key);
                }
                Some(value) => {
                    story.insert(key.to_string(), json!(value));
                }
                None => {}
            }
        }
    }
    list.sort_by(|a, b| match (a.as_object(), b.as_object()) {
        (Some(a), Some(b)) => by_days(a, b),
        _ => std::cmp::Ordering::Equal,
    });
    let count = list.len();
    let untranslated_ids = |language: &str| -> Vec<String> { list.iter().filter(|c| c.get("translations").filter(|t| !t.is_null()).and_then(|t| t.get(language)).is_none()).filter_map(id_of).collect() };
    let untold: Vec<(&str, Vec<String>)> = LANGUAGES.iter().map(|l| (*l, untranslated_ids(l))).collect();
    story.insert("chapters".into(), Value::Array(list));
    story.insert("saved".into(), json!(stamp));
    std::fs::create_dir_all(join(&node.dir, STORY_DIR))?;
    write_json(&story_file(node), &story)?;
    let view = show_story(node, found, None)?;
    let mine = kept.as_ref().and_then(|kept| view["chapters"].as_array().and_then(|all| all.iter().find(|c| c["id"] == json!(kept))));
    let mut untranslated = Object::new();
    if let Some(original) = view["original"].as_str() {
        for (language, ids) in untold {
            if language != original {
                untranslated.insert(language.to_string(), json!(ids));
            }
        }
    }
    Ok(json!({
        "node": node.path,
        "chapter": kept,
        "language": language,
        "translation": translating,
        "untranslated": untranslated,
        "replaced": replaced,
        "removed": removed,
        "chapters": count,
        "references": references,
        // What the chapter's days hold and how much of it the story cites: for the writer to see what it left out.
        "period": mine.map(|mine| json!({ "emails": mine["emails"], "cited": mine["cited"], "uncited": mine["uncited"].as_array().map(|all| all.iter().map(|u| u["key"].clone()).collect::<Vec<_>>()).unwrap_or_default() })),
        "coverage": view["coverage"],
        "saved": stamp,
    }))
}

/// Forgets the story: its folder (`_story`) goes to the trash, nothing else changes.
pub fn clear_story(cx: &Cx, node: &TreeNode, trash_root: &str) -> Result<Value> {
    if !exists(&story_file(node)) {
        return Ok(json!({ "node": node.path, "cleared": false, "movedTo": null }));
    }
    // The folder as a whole, so that `trash restore` puts the story back where it was.
    let moved_to = to_trash(cx, trash_root, &join(&node.dir, STORY_DIR))?;
    Ok(json!({ "node": node.path, "cleared": true, "movedTo": moved_to }))
}

/// What a story is written from, in the order of time: the node's emails (each with what it says itself when
/// `text` is asked, without what it quotes), their attachments with the version each is, the versions with what
/// they were made from and what was said to have changed, the documents and the meetings; and what the story
/// kept so far covers. Hidden emails are in it, flagged.
pub fn story_sources(node: &TreeNode, found: &Workstreams, from: Option<&str>, to: Option<&str>, text: bool) -> Result<Value> {
    let view = show_story(node, Some(found), None)?;
    let mut version_of: HashMap<&str, &str> = HashMap::new();
    for v in &found.versions {
        for s in &v.sightings {
            version_of.insert(&s.file, &v.id);
        }
    }
    let g = ground(node, Some(found))?;
    let chapters: Vec<&Value> = view["chapters"].as_array().map(|all| all.iter().collect()).unwrap_or_default();
    let mut cited: HashSet<String> = HashSet::new();
    for c in &chapters {
        cited_emails(&g, c["text"].as_str().unwrap_or(""), &mut cited);
    }
    let within = |day: Option<&str>| from.is_none_or(|from| day.is_some_and(|day| day >= from)) && to.is_none_or(|to| day.is_some_and(|day| day <= to));
    let mut entries: Vec<EmailEntry> = read_emails(node)?.into_iter().filter(|e| within(day_of(e).as_deref())).collect();
    entries.sort_by(|a, b| compare(sent_of(a), sent_of(b)));
    let mut emails = Vec::new();
    for entry in &entries {
        let email = &entry.email;
        let own = email_own_text(entry)?;
        let day = day_of(entry);
        let mut row = Object::new();
        row.insert("key".into(), json!(key_of(entry)));
        copy(&mut row, email, "sent");
        row.insert("from".into(), json!(who(email.get("from"))));
        row.insert("to".into(), json!(email.get("to").and_then(Value::as_array).map(|all| all.iter().filter_map(|p| who(Some(p))).collect::<Vec<_>>()).unwrap_or_default()));
        copy(&mut row, email, "subject");
        row.insert("hidden".into(), json!(is_true(email.get("hidden"))));
        row.insert("meetingRequest".into(), json!(is_true(email.get("meetingRequest"))));
        let chapter = chapters.iter().find(|c| c.as_object().is_some_and(|c| inside(c, day.as_deref()))).map(|c| c["id"].clone());
        row.insert("chapter".into(), chapter.unwrap_or(Value::Null));
        row.insert("cited".into(), json!(cited.contains(key_of(entry))));
        row.insert("chars".into(), json!(utf16_len(&own)));
        if text {
            row.insert("text".into(), json!(utf16_slice(&own, 0, SOURCE_TEXT)));
            row.insert("cut".into(), json!(utf16_len(&own) > SOURCE_TEXT));
        }
        row.insert(
            "attachments".into(),
            attachments_of(email)
                .iter()
                .map(|a| {
                    let file = a.get("file").and_then(Value::as_str).filter(|f| !f.is_empty()).map(|f| join_tidy(&entry.dir, f));
                    let mut row = Object::new();
                    row.insert("name".into(), a.get("name").cloned().unwrap_or(Value::Null));
                    row.insert("saved".into(), json!(file.as_ref().is_some_and(|f| exists(f))));
                    row.insert("version".into(), json!(file.as_ref().and_then(|f| version_of.get(f.as_str()))));
                    row.insert("archived".into(), json!(is_true(a.get("archived"))));
                    row.insert("document".into(), json!(is_true(a.get("document"))));
                    Value::Object(row)
                })
                .collect(),
        );
        emails.push(Value::Object(row));
    }
    let mut versions: Vec<&VersionView> = found.versions.iter().filter(|v| within(Some(&utf16_slice(&v.first, 0, 10)))).collect();
    versions.sort_by(|a, b| compare(&a.first, &b.first));
    let versions: Vec<Value> = versions
        .into_iter()
        .map(|v| {
            let stream = found.streams.iter().find(|s| s.id == v.stream).filter(|s| s.named);
            let count = |state: &str| v.changes.as_ref().map_or(0, |c| c.pages.iter().filter(|p| p.state == state).count());
            let mut met: Vec<&String> = Vec::new();
            for s in &v.sightings {
                if let Some(email) = &s.email
                    && !met.contains(&email) {
                        met.push(email);
                    }
            }
            json!({
                "id": v.id, "name": v.name, "first": v.first, "pages": v.pages,
                "workstream": stream.map(|s| &s.name),
                "current": v.current, "status": v.status,
                "from": v.links.iter().map(|l| json!({ "version": l.from, "kind": l.kind })).collect::<Vec<_>>(),
                "change": v.change,
                "changes": v.changes.as_ref().map(|c| json!({ "against": c.against, "changed": count("changed"), "added": count("new"), "removed": c.removed.len(), "same": count("same") })),
                "emails": met,
            })
        })
        .collect();
    let story_chapters: Vec<Value> = chapters
        .iter()
        .map(|c| {
            let mut row = Object::new();
            for key in ["id", "title", "from", "to", "saved", "emails", "cited"] {
                if let Some(value) = c.get(key) {
                    row.insert(key.to_string(), value.clone());
                }
            }
            Value::Object(row)
        })
        .collect();
    let meetings: Vec<&Value> = found.meetings.iter().filter(|m| within(m.get("date").and_then(Value::as_str).filter(|d| !d.is_empty()).map(|d| utf16_slice(d, 0, 10)).as_deref())).collect();
    Ok(json!({
        "node": node.path,
        "story": { "written": view["written"], "title": view["title"], "saved": view["saved"], "chapters": story_chapters, "coverage": view["coverage"] },
        "emails": emails,
        "versions": versions,
        "documents": g.documents.iter().filter(|d| within(Some(&utf16_slice(&d.date, 0, 10)))).map(|d| json!({ "name": d.name, "date": d.date, "version": version_of.get(d.file.as_str()) })).collect::<Vec<_>>(),
        "meetings": meetings,
    }))
}
