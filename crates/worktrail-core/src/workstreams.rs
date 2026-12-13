//! Port of src/workstreams.ts: the workstreams of a node (`workstream detect / pages / save`): the lines of work
//! its saved emails and attachments show, the documents each one produced and how each document came to its
//! latest form.
//!
//! The tool finds what can be counted (`lineage`): versions, what each was made from, which pages changed. What
//! needs judgement is said by the user or the assistant and kept in node.json (`workstreams`): which lines belong
//! to one workstream and what it is called, where a version stands, what changed in words, a link that is not
//! true. A version nobody placed follows the version it was made from; else it stays in the line the tool found.

use crate::documents::read_documents;
use crate::emails::{EmailEntry, attachments_of, read_emails};
use crate::errors::{Error, Result};
use crate::lineage::{Link, PageChange, Sighting, Version, lineage, page_title};
use crate::page_text::page_texts;
use crate::paths::join_tidy;
use crate::ports::Pdf;
use crate::settings::{js_string, truthy};
use crate::store::TreeNode;
use crate::text::{compare, js_re, js_sort, js_trim, utf16_len, utf16_slice};
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};
use worktrail_contract::Object;

pub const STREAM_STATUS: [&str; 3] = ["active", "quiet", "closed"];
pub const VERSION_STATUS: [&str; 4] = ["draft", "in-review", "sent", "final"];

fn readable_name(name: &str) -> bool {
    js_re!(r"(?i)\.(pdf|pptx|docx|xlsx)$").is_match(name)
}

#[derive(Debug, Clone)]
pub struct StreamView {
    pub id: String,
    pub name: String,
    pub about: Option<String>,
    pub status: String,
    /// "said": by the user or the assistant. "dates": from the day of its last change.
    pub status_from: &'static str,
    /// False for a line the tool found that nobody named yet.
    pub named: bool,
    /// The user hid it (`workstream hide`): not drawn unless hidden ones are asked for. Reported, never left out.
    pub hidden: bool,
    pub versions: Vec<String>,
    pub emails: usize,
    pub from: Option<String>,
    pub to: Option<String>,
    pub people: Vec<(String, usize)>,
}

#[derive(Debug, Clone)]
pub struct SightingView {
    pub file: String,
    pub name: String,
    pub at: String,
    pub email: Option<String>,
    pub subject: Option<String>,
    pub from: Option<String>,
    pub to: Vec<String>,
    pub archived: bool,
    pub document: bool,
}

#[derive(Debug, Clone)]
pub struct VersionView {
    pub id: String,
    pub name: String,
    pub label: String,
    pub first: String,
    pub pages: usize,
    pub formats: Vec<String>,
    pub stream: String,
    /// Nothing later in its workstream was made from it.
    pub current: bool,
    /// The user hid this version by itself; a version of a hidden workstream is not marked here.
    pub hidden: bool,
    pub status: Option<String>,
    pub change: Option<String>,
    pub links: Vec<Link>,
    pub changes: Option<crate::lineage::Changes>,
    pub titles: Vec<String>,
    pub sightings: Vec<SightingView>,
}

#[derive(Debug, Clone)]
pub struct EmailView {
    pub key: String,
    /// As the email holds it: a time, null, or nothing at all.
    pub sent: Option<Value>,
    pub from: Option<String>,
    pub subject: Value,
    pub stream: Option<String>,
    pub files: usize,
}

#[derive(Debug, Clone)]
pub struct Workstreams {
    pub node: String,
    pub saved: Option<String>,
    pub streams: Vec<StreamView>,
    pub versions: Vec<VersionView>,
    pub emails: Vec<EmailView>,
    /// title and date of the meetings linked to the node.
    pub meetings: Vec<Value>,
}

/// A number as JavaScript writes it in JSON: 1, not 1.0.
pub fn num(x: f64) -> Value {
    if x.fract() == 0.0 && x.abs() < 9e15 { json!(x as i64) } else { json!(x) }
}

pub fn link_json(l: &Link) -> Value {
    json!({ "from": l.from, "kind": l.kind, "text": num(l.text), "name": num(l.name), "strong": l.strong })
}

pub fn page_json(p: &PageChange) -> Value {
    json!({ "page": p.page, "state": p.state, "was": p.was })
}

impl VersionView {
    fn count(&self, state: &str) -> usize {
        self.changes.as_ref().map_or(0, |c| c.pages.iter().filter(|p| p.state == state).count())
    }

    pub fn json(&self) -> Value {
        json!({
            "id": self.id, "name": self.name, "label": self.label, "first": self.first, "pages": self.pages, "formats": self.formats, "stream": self.stream,
            "current": self.current, "hidden": self.hidden, "status": self.status, "change": self.change,
            "links": self.links.iter().map(link_json).collect::<Vec<_>>(),
            "changes": self.changes.as_ref().map(|c| json!({
                "against": c.against, "same": self.count("same"), "changed": self.count("changed"), "added": self.count("new"), "removed": c.removed,
                "pages": c.pages.iter().map(page_json).collect::<Vec<_>>(),
            })),
            "titles": self.titles,
            "sightings": self.sightings.iter().map(|s| json!({
                "file": s.file, "name": s.name, "at": s.at, "email": s.email, "subject": s.subject, "from": s.from, "to": s.to, "archived": s.archived, "document": s.document,
            })).collect::<Vec<_>>(),
        })
    }
}

impl StreamView {
    pub fn json(&self) -> Value {
        let mut out = Object::new();
        out.insert("id".into(), json!(self.id));
        out.insert("name".into(), json!(self.name));
        out.insert("about".into(), json!(self.about));
        out.insert("status".into(), json!(self.status));
        out.insert("statusFrom".into(), json!(self.status_from));
        out.insert("named".into(), json!(self.named));
        out.insert("hidden".into(), json!(self.hidden));
        out.insert("versions".into(), json!(self.versions));
        out.insert("emails".into(), json!(self.emails));
        if let Some(from) = &self.from {
            out.insert("from".into(), json!(from));
        }
        if let Some(to) = &self.to {
            out.insert("to".into(), json!(to));
        }
        out.insert("people".into(), self.people.iter().map(|(name, emails)| json!({ "name": name, "emails": emails })).collect());
        Value::Object(out)
    }
}

impl EmailView {
    pub fn json(&self) -> Value {
        let mut out = Object::new();
        out.insert("key".into(), json!(self.key));
        if let Some(sent) = &self.sent {
            out.insert("sent".into(), sent.clone());
        }
        out.insert("from".into(), json!(self.from));
        out.insert("subject".into(), self.subject.clone());
        out.insert("stream".into(), json!(self.stream));
        out.insert("files".into(), json!(self.files));
        Value::Object(out)
    }
}

impl Workstreams {
    pub fn json(&self) -> Value {
        json!({
            "node": self.node, "saved": self.saved,
            "streams": self.streams.iter().map(StreamView::json).collect::<Vec<_>>(),
            "versions": self.versions.iter().map(VersionView::json).collect::<Vec<_>>(),
            "emails": self.emails.iter().map(EmailView::json).collect::<Vec<_>>(),
            "meetings": self.meetings,
        })
    }
}

/// What reads the pages and tells the time.
pub struct Reader<'a> {
    pub pdf: &'a dyn Pdf,
    pub tool_dir: &'a str,
    /// The moment of the call, as the clock writes it.
    pub now: String,
}

pub struct Found {
    pub view: Workstreams,
    pub versions: Vec<Version>,
}

fn person(p: Option<&Value>) -> Option<String> {
    let p = p.filter(|p| truthy(p))?;
    ["name", "address"].iter().find_map(|key| p.get(*key).filter(|v| truthy(v)).map(|v| js_string(Some(v))))
}

fn text_of<'a>(email: &'a Object, key: &str) -> Option<&'a str> {
    email.get(key).and_then(Value::as_str)
}

fn status_by_date(now: &str, last: Option<&str>) -> &'static str {
    let idle = match (crate::dates::parse_ms(now), last.and_then(crate::dates::parse_ms)) {
        (Some(now), Some(last)) => (now - last) / 86_400_000.0,
        _ => f64::NAN,
    };
    if idle <= 14.0 {
        "active"
    } else if idle <= 45.0 {
        "quiet"
    } else {
        "closed"
    }
}

fn strings(value: Option<&Value>) -> Vec<String> {
    value.and_then(Value::as_array).map(|all| all.iter().filter_map(|v| v.as_str().map(str::to_string)).collect()).unwrap_or_default()
}

pub fn find(reader: &Reader, node: &TreeNode) -> Result<Found> {
    let entries = read_emails(node)?;
    let key_of = |e: &EmailEntry| text_of(&e.email, "key").unwrap_or("").to_string();
    struct Meta<'a> {
        email: Option<&'a EmailEntry>,
        archived: bool,
        document: bool,
    }
    let mut meta: HashMap<String, Meta> = HashMap::new();
    let mut raw: Vec<Sighting> = Vec::new();
    for entry in &entries {
        for a in attachments_of(&entry.email) {
            let Some(file) = a.get("file").and_then(Value::as_str).filter(|f| !f.is_empty()) else { continue };
            let file = join_tidy(&entry.dir, file);
            meta.insert(file.clone(), Meta { email: Some(entry), archived: a.get("archived") == Some(&Value::Bool(true)), document: a.get("document") == Some(&Value::Bool(true)) });
            let at = ["sent", "received", "added"].iter().find_map(|k| entry.email.get(*k).filter(|v| !v.is_null())).and_then(Value::as_str).unwrap_or("");
            raw.push(Sighting { file, name: a.get("name").and_then(Value::as_str).unwrap_or("").to_string(), size: a.get("size").and_then(Value::as_f64).unwrap_or(0.0), at: at.to_string(), email: key_of(entry), pages: None });
        }
    }
    // What was written in the case is part of the story too.
    for d in read_documents(node)? {
        if d.location != "documents" || !readable_name(&d.name) {
            continue;
        }
        meta.insert(d.file.clone(), Meta { email: None, archived: false, document: true });
        raw.push(Sighting { email: format!("document:{}", d.file), file: d.file, name: d.name, size: d.size as f64, at: d.modified, pages: None });
    }
    let files: Vec<String> = raw.iter().filter(|s| readable_name(&s.file)).map(|s| s.file.clone()).collect();
    let mut texts = page_texts(reader.pdf, reader.tool_dir, &files)?;
    for s in &mut raw {
        s.pages = texts.remove(&s.file).flatten();
    }
    let mut versions = lineage(&raw);

    let saved = node.data.0.get("workstreams").filter(|s| s.is_object());
    let said_streams: Vec<&Value> = saved.and_then(|s| s.get("streams")).and_then(Value::as_array).map(|all| all.iter().collect()).unwrap_or_default();
    let cut: HashSet<(String, String)> = saved
        .and_then(|s| s.get("cut"))
        .and_then(Value::as_array)
        .map(|all| all.iter().filter_map(|pair| Some((pair.get(0)?.as_str()?.to_string(), pair.get(1)?.as_str()?.to_string()))).collect())
        .unwrap_or_default();
    for v in &mut versions {
        let id = v.id.clone();
        v.links.retain(|l| !cut.contains(&(id.clone(), l.from.clone())));
    }
    let known: HashSet<&str> = versions.iter().map(|v| v.id.as_str()).collect();

    // The lines the tool finds: versions joined by strong links, and single files that came in one email.
    let mut root: HashMap<String, String> = versions.iter().map(|v| (v.id.clone(), v.id.clone())).collect();
    fn top(root: &HashMap<String, String>, id: &str) -> String {
        let mut at = id.to_string();
        while root[&at] != at {
            at = root[&at].clone();
        }
        at
    }
    for v in &versions {
        for l in &v.links {
            if l.strong && known.contains(l.from.as_str()) {
                let (a, b) = (top(&root, &v.id), top(&root, &l.from));
                root.insert(a, b);
            }
        }
    }
    let mut size: HashMap<String, usize> = HashMap::new();
    for v in &versions {
        *size.entry(top(&root, &v.id)).or_insert(0) += 1;
    }
    let mut alone: HashMap<String, String> = HashMap::new();
    for v in &versions {
        if size.get(&top(&root, &v.id)) != Some(&1) {
            continue;
        }
        let email = v.sightings[0].email.clone();
        match alone.get(&email) {
            None => {
                alone.insert(email, v.id.clone());
            }
            Some(first) => {
                let (a, b) = (top(&root, &v.id), top(&root, first));
                root.insert(a, b);
            }
        }
    }

    // The workstreams that were said hold the versions they name; a version nobody placed follows where it came from.
    let mut stream_of: HashMap<String, String> = HashMap::new();
    for s in &said_streams {
        let Some(sid) = s.get("id").and_then(Value::as_str) else { continue };
        for id in strings(s.get("versions")) {
            if known.contains(id.as_str()) && !stream_of.contains_key(&id) {
                stream_of.insert(id, sid.to_string());
            }
        }
    }
    for v in &versions {
        if stream_of.contains_key(&v.id) {
            continue;
        }
        let from = v.links.iter().find(|l| l.strong).and_then(|strong| stream_of.get(&strong.from)).cloned();
        stream_of.insert(v.id.clone(), from.unwrap_or_else(|| format!("auto-{}", top(&root, &v.id))));
    }
    // Lines found after the first one of a group was placed go with it.
    let mut auto_home: Vec<(String, String)> = Vec::new();
    for v in &versions {
        if !stream_of[&v.id].starts_with("auto-") {
            continue;
        }
        let said = versions.iter().find(|u| top(&root, &u.id) == top(&root, &v.id) && !stream_of[&u.id].starts_with("auto-"));
        if let Some(said) = said {
            auto_home.push((v.id.clone(), stream_of[&said.id].clone()));
        }
    }
    stream_of.extend(auto_home);

    // Emails: with the workstream of the files they carry, else of the last files of their conversation.
    let mut email_stream: HashMap<&str, &str> = HashMap::new();
    for v in &versions {
        for s in &v.sightings {
            email_stream.entry(s.email.as_str()).or_insert(stream_of[&v.id].as_str());
        }
    }
    let sent_of = |e: &EmailEntry| text_of(&e.email, "sent").unwrap_or("").to_string();
    let mut talks: Vec<(String, Vec<&EmailEntry>)> = Vec::new();
    for e in &entries {
        let k = e.email.get("conversationId").filter(|v| !v.is_null()).map(|v| js_string(Some(v))).unwrap_or_else(|| key_of(e));
        match talks.iter_mut().find(|(key, _)| *key == k) {
            Some((_, list)) => list.push(e),
            None => talks.push((k, vec![e])),
        }
    }
    let mut of_email: HashMap<String, Option<String>> = HashMap::new();
    for (_, list) in &mut talks {
        list.sort_by(|a, b| compare(&sent_of(a), &sent_of(b)));
        let mut last: Option<String> = None;
        let mut waiting: Vec<String> = Vec::new();
        for e in list.iter() {
            let key = key_of(e);
            if let Some(own) = email_stream.get(key.as_str()) {
                last = Some(own.to_string());
                for k in waiting.drain(..) {
                    of_email.insert(k, last.clone());
                }
            }
            of_email.insert(key.clone(), last.clone());
            if last.is_none() {
                waiting.push(key);
            }
        }
    }

    let hidden = node.data.0.get("workstreamsHidden");
    let hidden_versions: HashSet<String> = strings(hidden.and_then(|h| h.get("versions"))).into_iter().collect();
    let hidden_lines: HashSet<String> = strings(hidden.and_then(|h| h.get("lines"))).into_iter().collect();
    let mut children: HashMap<&str, Vec<&str>> = HashMap::new();
    for v in &versions {
        for l in &v.links {
            if l.kind != "draws" && l.kind != "related" {
                children.entry(l.from.as_str()).or_default().push(v.id.as_str());
            }
        }
    }
    let views: Vec<VersionView> = versions
        .iter()
        .map(|v| {
            let said = saved.and_then(|s| s.get("versions")).and_then(|all| all.get(&v.id));
            let stream = stream_of[&v.id].clone();
            let word = |key: &str| said.and_then(|s| s.get(key)).filter(|x| !x.is_null()).map(|x| js_string(Some(x)));
            VersionView {
                id: v.id.clone(),
                name: v.name.clone(),
                label: v.label.clone(),
                first: v.first.clone(),
                pages: v.pages,
                formats: v.formats.clone(),
                current: !children.get(v.id.as_str()).is_some_and(|ids| ids.iter().any(|id| stream_of[*id] == stream)),
                stream,
                hidden: hidden_versions.contains(&v.id),
                status: word("status"),
                change: word("change"),
                links: v.links.clone(),
                changes: v.changes.clone(),
                titles: v.text.iter().map(|p| page_title(p)).collect(),
                sightings: v
                    .sightings
                    .iter()
                    .map(|s| {
                        let m = meta.get(&s.file);
                        let e = m.and_then(|m| m.email).map(|e| &e.email);
                        let word = |key: &str| e.and_then(|e| e.get(key)).filter(|x| !x.is_null()).map(|x| js_string(Some(x)));
                        SightingView {
                            file: s.file.clone(),
                            name: s.name.clone(),
                            at: s.at.clone(),
                            email: word("key"),
                            subject: word("subject"),
                            from: person(e.and_then(|e| e.get("from"))),
                            to: e.and_then(|e| e.get("to")).and_then(Value::as_array).map(|all| all.iter().filter_map(|p| person(Some(p))).collect()).unwrap_or_default(),
                            archived: m.is_some_and(|m| m.archived),
                            document: m.is_some_and(|m| m.document),
                        }
                    })
                    .collect(),
            }
        })
        .collect();

    let mut ids: Vec<&str> = Vec::new();
    for v in &views {
        if !ids.contains(&v.stream.as_str()) {
            ids.push(&v.stream);
        }
    }
    let mut streams: Vec<StreamView> = ids
        .into_iter()
        .map(|id| {
            let mut own: Vec<&VersionView> = views.iter().filter(|v| v.stream == id).collect();
            own.sort_by(|a, b| compare(&a.first, &b.first));
            let said = said_streams.iter().find(|s| s.get("id").and_then(Value::as_str) == Some(id));
            let mail: Vec<&EmailEntry> = entries.iter().filter(|e| of_email.get(&key_of(e)).and_then(Option::as_deref) == Some(id)).collect();
            let mut dates: Vec<String> = own.iter().map(|v| v.first.clone()).chain(mail.iter().map(|e| sent_of(e))).filter(|d| !d.is_empty()).collect();
            js_sort(&mut dates);
            let mut people: Vec<(String, usize)> = Vec::new();
            for e in &mail {
                if let Some(name) = person(e.email.get("from")) {
                    match people.iter_mut().find(|(n, _)| *n == name) {
                        Some((_, count)) => *count += 1,
                        None => people.push((name, 1)),
                    }
                }
            }
            people.sort_by_key(|a| std::cmp::Reverse(a.1));
            people.truncate(8);
            let latest = own[own.len() - 1];
            let word = |key: &str| said.and_then(|s| s.get(key)).filter(|x| !x.is_null()).map(|x| js_string(Some(x)));
            let said_status = said.and_then(|s| s.get("status")).filter(|x| truthy(x)).is_some();
            StreamView {
                id: id.to_string(),
                name: word("name").unwrap_or_else(|| js_re!(r"\.[A-Za-z0-9]{2,5}$").replace(&latest.name, "").into_owned()),
                about: word("about"),
                status: word("status").unwrap_or_else(|| status_by_date(&reader.now, dates.last().map(String::as_str)).to_string()),
                status_from: if said_status { "said" } else { "dates" },
                named: said.is_some(),
                hidden: own.iter().filter(|v| hidden_lines.contains(&v.id)).count() * 2 > own.len(),
                versions: own.iter().map(|v| v.id.clone()).collect(),
                emails: mail.len(),
                from: dates.first().cloned(),
                to: dates.last().cloned(),
                people,
            }
        })
        .collect();
    streams.sort_by(|a, b| b.named.cmp(&a.named).then_with(|| compare(a.from.as_deref().unwrap_or(""), b.from.as_deref().unwrap_or(""))));

    let mut emails: Vec<EmailView> = entries
        .iter()
        .map(|e| EmailView {
            key: key_of(e),
            sent: e.email.get("sent").cloned(),
            from: person(e.email.get("from")),
            subject: e.email.get("subject").cloned().unwrap_or(Value::Null),
            stream: of_email.get(&key_of(e)).cloned().flatten(),
            files: attachments_of(&e.email).iter().filter(|a| a.get("file").is_some_and(truthy)).count(),
        })
        .collect();
    emails.sort_by(|a, b| compare(a.sent.as_ref().and_then(Value::as_str).unwrap_or(""), b.sent.as_ref().and_then(Value::as_str).unwrap_or("")));

    let saved_at = saved.and_then(|s| s.get("saved")).and_then(Value::as_str).map(str::to_string);
    Ok(Found { view: Workstreams { node: node.path.clone(), saved: saved_at, streams, versions: views, emails, meetings: Vec::new() }, versions })
}

pub fn detect_workstreams(reader: &Reader, node: &TreeNode, meetings: Vec<Value>) -> Result<Workstreams> {
    Ok(Workstreams { meetings, ..find(reader, node)?.view })
}

/// The same, with the text of every page (by version id): what the node's page of workstreams is drawn from.
#[allow(clippy::type_complexity)]
pub fn workstreams_with_text(reader: &Reader, node: &TreeNode, meetings: Vec<Value>) -> Result<(Workstreams, Vec<(String, Vec<String>)>)> {
    let found = find(reader, node)?;
    let text = found.versions.iter().map(|v| (v.id.clone(), v.text.iter().map(|p| utf16_slice(p, 0, 4000)).collect())).collect();
    Ok((Workstreams { meetings, ..found.view }, text))
}

fn no_version(node: &TreeNode, id: &str) -> Error {
    Error::usage(format!("\"{}\" has no version \"{id}\". Its versions are listed by: workstream detect", node.path))
}

/// One version page by page: each page's text, and for a changed page the text it had before.
pub fn version_pages(reader: &Reader, node: &TreeNode, id: &str, wanted: &[usize]) -> Result<Value> {
    let found = find(reader, node)?;
    let version = found.versions.iter().find(|v| v.id == id || v.id.starts_with(id)).filter(|_| utf16_len(id) >= 4).ok_or_else(|| no_version(node, id))?;
    let shown = found.view.versions.iter().find(|v| v.id == version.id).ok_or_else(|| no_version(node, id))?;
    let before = version.changes.as_ref().and_then(|c| found.versions.iter().find(|v| v.id == c.against));
    let mut pages = Vec::new();
    for (i, text) in version.text.iter().enumerate() {
        if !wanted.is_empty() && !wanted.contains(&(i + 1)) {
            continue;
        }
        let change = version.changes.as_ref().and_then(|c| c.pages.get(i));
        let mut page = Object::new();
        page.insert("page".into(), json!(i + 1));
        page.insert("title".into(), json!(shown.titles.get(i).cloned().unwrap_or_default()));
        page.insert("state".into(), json!(change.map(|c| c.state)));
        page.insert("text".into(), json!(utf16_slice(text, 0, 6000)));
        if let (Some(change), Some(before)) = (change.filter(|c| c.state == "changed"), before)
            && let Some(was) = change.was {
                page.insert("was".into(), json!(was));
                page.insert("before".into(), json!(utf16_slice(before.text.get(was - 1).map_or("", String::as_str), 0, 6000)));
            }
        pages.push(Value::Object(page));
    }
    let removed: Vec<Value> = version
        .changes
        .as_ref()
        .map(|c| c.removed.iter().map(|n| json!({ "page": n, "title": page_title(before.and_then(|b| b.text.get(n - 1)).map_or("", String::as_str)) })).collect())
        .unwrap_or_default();
    Ok(json!({
        "node": node.path,
        "version": { "id": shown.id, "name": shown.name, "label": shown.label, "first": shown.first, "pages": shown.pages, "stream": shown.stream, "status": shown.status, "change": shown.change },
        "against": before.map(|b| json!({ "id": b.id, "name": b.name, "first": b.first })),
        "removed": removed,
        "pages": pages,
    }))
}

/// One version of the node with the files it was met in.
pub fn find_version(reader: &Reader, node: &TreeNode, id: &str) -> Result<Version> {
    let found = find(reader, node)?;
    found.versions.into_iter().find(|v| utf16_len(id) >= 4 && (v.id == id || v.id.starts_with(id))).ok_or_else(|| no_version(node, id))
}

/// Checks what was said about the workstreams against the versions the node has, and keeps it in the node's data
/// (the caller saves the node).
pub fn save_workstreams(reader: &Reader, node: &mut TreeNode, given: &Value) -> Result<Value> {
    let bad = |why: String| Error::usage(format!("workstream save: {why}"));
    let Some(input) = given.as_object() else {
        return Err(bad("the file holds a JSON object {\"streams\": [...], \"versions\": {...}, \"cut\": [...]}".to_string()));
    };
    let versions = find(reader, node)?.versions;
    let known: HashSet<&str> = versions.iter().map(|v| v.id.as_str()).collect();
    let path = node.path.clone();
    let need = |id: Option<&Value>, at: &str| -> Result<String> {
        match id.and_then(Value::as_str).filter(|id| known.contains(id)) {
            Some(id) => Ok(id.to_string()),
            None => Err(bad(format!("{at}: \"{}\" is not a version of \"{path}\" (ids come from workstream detect)", js_string(id)))),
        }
    };
    let Some(given_streams) = input.get("streams").and_then(Value::as_array) else {
        return Err(bad("\"streams\" is a list".to_string()));
    };
    let mut placed: Vec<(String, String)> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();
    let mut streams: Vec<Value> = Vec::new();
    for (i, s) in given_streams.iter().enumerate() {
        let at = format!("streams[{i}]");
        let id = s.get("id").and_then(Value::as_str).filter(|id| js_re!(r"^[a-z0-9][a-z0-9-]{0,39}$").is_match(id) && !id.starts_with("auto-"));
        let Some(id) = id else {
            return Err(bad(format!("{at}.id is a short name in small letters, digits and \"-\" (not starting with \"auto-\")")));
        };
        if !seen.insert(id.to_string()) {
            return Err(bad(format!("{at}.id \"{id}\" is given twice")));
        }
        let Some(name) = s.get("name").and_then(Value::as_str).map(js_trim).filter(|n| !n.is_empty()) else {
            return Err(bad(format!("{at}.name is the workstream's name")));
        };
        if s.get("about").is_some_and(|a| !a.is_string()) {
            return Err(bad(format!("{at}.about is text")));
        }
        if s.get("status").is_some_and(|status| !status.as_str().is_some_and(|t| STREAM_STATUS.contains(&t))) {
            return Err(bad(format!("{at}.status is one of: {}", STREAM_STATUS.join(", "))));
        }
        let Some(listed) = s.get("versions").and_then(Value::as_array).filter(|v| !v.is_empty()) else {
            return Err(bad(format!("{at}.versions lists the ids of its versions")));
        };
        let mut ids = Vec::new();
        for v in listed {
            ids.push(need(Some(v), &format!("{at}.versions"))?);
        }
        for v in &ids {
            if let Some((_, other)) = placed.iter().find(|(known, _)| known == v) {
                return Err(bad(format!("version \"{v}\" is in two workstreams (\"{other}\" and \"{id}\")")));
            }
            placed.push((v.clone(), id.to_string()));
        }
        let mut kept = Object::new();
        kept.insert("id".into(), json!(id));
        kept.insert("name".into(), json!(name));
        if let Some(about) = s.get("about").and_then(Value::as_str).filter(|a| !a.is_empty()) {
            kept.insert("about".into(), json!(js_trim(about)));
        }
        if let Some(status) = s.get("status").and_then(Value::as_str) {
            kept.insert("status".into(), json!(status));
        }
        kept.insert("versions".into(), json!(ids));
        streams.push(Value::Object(kept));
    }
    let mut said = Object::new();
    if let Some(given_versions) = input.get("versions") {
        let Some(given_versions) = given_versions.as_object() else {
            return Err(bad("\"versions\" is an object by version id".to_string()));
        };
        for (id, v) in crate::json::js_order(given_versions.clone()) {
            need(Some(&json!(id)), "versions")?;
            if v.get("status").is_some_and(|status| !status.as_str().is_some_and(|t| VERSION_STATUS.contains(&t))) {
                return Err(bad(format!("versions.{id}.status is one of: {}", VERSION_STATUS.join(", "))));
            }
            if v.get("change").is_some_and(|c| !c.is_string()) {
                return Err(bad(format!("versions.{id}.change is text")));
            }
            let status = v.get("status").and_then(Value::as_str);
            let change = v.get("change").and_then(Value::as_str).filter(|c| !c.is_empty());
            if status.is_some() || change.is_some() {
                let mut kept = Object::new();
                if let Some(status) = status {
                    kept.insert("status".into(), json!(status));
                }
                if let Some(change) = change {
                    kept.insert("change".into(), json!(utf16_slice(js_trim(change), 0, 1200)));
                }
                said.insert(id, Value::Object(kept));
            }
        }
    }
    let mut cut: Vec<Value> = Vec::new();
    if let Some(given_cut) = input.get("cut") {
        let wrong = || bad("\"cut\" is a list of [version, the version it does not come from]".to_string());
        for pair in given_cut.as_array().ok_or_else(wrong)? {
            let pair = pair.as_array().filter(|p| p.len() == 2).ok_or_else(wrong)?;
            cut.push(json!([need(pair.first(), "cut")?, need(pair.get(1), "cut")?]));
        }
    }
    let replaced = node.data.0.contains_key("workstreams");
    let total = versions.len();
    let saved = reader.now.clone();
    let mut kept = Object::new();
    kept.insert("streams".into(), json!(streams));
    if !said.is_empty() {
        kept.insert("versions".into(), Value::Object(said));
    }
    if !cut.is_empty() {
        kept.insert("cut".into(), json!(cut));
    }
    kept.insert("saved".into(), json!(saved));
    node.data.set("workstreams", Value::Object(kept));
    Ok(json!({ "node": node.path, "replaced": replaced, "streams": streams.len(), "versions": placed.len(), "unplaced": total - placed.len(), "saved": saved }))
}

/// Hides workstreams and versions on the node's page of workstreams, or shows them again. Each id is a
/// workstream's or a version's, as `workstream detect` gives them. Only a mark for what lists show: nothing else
/// depends on it. The caller saves the node.
pub fn hide_workstreams(reader: &Reader, node: &mut TreeNode, ids: &[String], hidden: bool) -> Result<Value> {
    let view = find(reader, node)?.view;
    let marks = node.data.0.get("workstreamsHidden");
    // In the order they were put in, as upstream's sets hold them (they are written sorted).
    let mut versions = strings(marks.and_then(|h| h.get("versions")));
    let mut lines = strings(marks.and_then(|h| h.get("lines")));
    versions.dedup();
    lines.dedup();
    let switch = |set: &mut Vec<String>, id: &str| {
        set.retain(|x| x != id);
        if hidden {
            set.push(id.to_string());
        }
    };
    let mut streams: Vec<String> = Vec::new();
    let mut single: Vec<String> = Vec::new();
    for id in ids {
        if let Some(stream) = view.streams.iter().find(|s| s.id == *id) {
            for v in &stream.versions {
                switch(&mut lines, v);
            }
            streams.push(stream.id.clone());
            continue;
        }
        let version = view.versions.iter().find(|v| utf16_len(id) >= 4 && (v.id == *id || v.id.starts_with(id.as_str())));
        let Some(version) = version else {
            return Err(Error::usage(format!("\"{}\" has no workstream or version \"{id}\". They are listed by: workstream detect", node.path)));
        };
        switch(&mut versions, &version.id);
        single.push(version.id.clone());
    }
    if versions.is_empty() && lines.is_empty() {
        node.data.delete("workstreamsHidden");
    } else {
        let mut kept = Object::new();
        for (key, mut set) in [("versions", versions), ("lines", lines)] {
            if !set.is_empty() {
                js_sort(&mut set);
                set.dedup();
                kept.insert(key.to_string(), json!(set));
            }
        }
        node.data.set("workstreamsHidden", Value::Object(kept));
    }
    Ok(json!({ "node": node.path, "hidden": hidden, "streams": streams, "versions": single }))
}

/// Forgets what was said about the workstreams. The caller saves the node.
pub fn clear_workstreams(node: &mut TreeNode) -> Value {
    let had = node.data.0.contains_key("workstreams");
    node.data.delete("workstreams");
    json!({ "node": node.path, "cleared": had })
}
