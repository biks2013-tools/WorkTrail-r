//! Port of src/search.ts: the search over what the nodes hold, and the check of the tree.

use crate::documents::{document_text, read_documents};
use crate::emails::{BODY_FILE, EMAIL_FILE, attachments_of, read_emails};
use crate::errors::Result;
use crate::files::list_files;
use crate::meetings::{LinkState, Meeting, read_links, resolved_links, transcript_text};
use crate::paths::{basename, exists, join, normalize};
use crate::store::{EMAILS_DIR, NOTES_FILE, Tree, TreeNode, list_dirs};
use crate::text::{js_trim, norm, utf16_len, utf16_slice};
use serde_json::{Value, json};

/// A text document larger than this is found by its name only (an adopted folder can hold large data files).
const MAX_SEARCHED_BYTES: u64 = 5 * 1024 * 1024;

fn read_text(path: &str) -> Result<String> {
    Ok(String::from_utf8_lossy(&std::fs::read(path)?).into_owned())
}

fn lines_with(text: &str, wanted: &str, limit: usize) -> Vec<String> {
    let mut out = Vec::new();
    for line in text.split('\n') {
        let line = line.strip_suffix('\r').unwrap_or(line);
        let lowered = norm(line);
        let Some(at) = lowered.find(wanted) else { continue };
        // The place is counted in the lowered line, in UTF-16 units, and used on the line as it is: as upstream.
        let start = utf16_len(&lowered[..at]).saturating_sub(80);
        out.push(js_trim(&utf16_slice(line, start, start + 240)).to_string());
        if out.len() >= limit {
            break;
        }
    }
    out
}

fn text<'a>(value: &'a serde_json::Map<String, Value>, key: &str) -> &'a str {
    value.get(key).and_then(Value::as_str).unwrap_or("")
}

/// Looks for the text in titles, tags, status, notes, documents, files, saved emails, attachment names and the
/// names of linked meetings. With `meetings` (the scanned meetings folder) the current names are used and, with
/// `transcripts` on, the transcripts too; without it only the names stored in the links.
pub fn search(nodes: &[&TreeNode], query: &str, meetings: Option<&[Meeting]>, transcripts: bool) -> Result<Vec<Value>> {
    let wanted = norm(query);
    let has = |t: &str| norm(t).contains(&wanted);
    let mut hits = Vec::new();
    for node in nodes {
        let mut add = |kind: &str, at: &str, said: &str| hits.push(json!({ "node": node.path, "id": node.data.id(), "type": kind, "where": at, "text": said }));
        let mut own = vec![node.data.title().to_string(), basename(&node.dir).to_string(), node.data.status().unwrap_or("").to_string()];
        own.extend(node.data.tags());
        if own.iter().any(|t| has(t)) {
            add("node", &normalize(&node.dir), node.data.title());
        }

        let notes = join(&node.dir, NOTES_FILE);
        if exists(&notes) {
            for line in lines_with(&read_text(&notes)?, &wanted, 5) {
                add("note", &notes, &line);
            }
        }

        for document in read_documents(node)? {
            let lines = if document.text && document.size <= MAX_SEARCHED_BYTES { lines_with(&document_text(&document)?, &wanted, 3) } else { Vec::new() };
            if !lines.is_empty() {
                for line in lines {
                    add("document", &document.file, &line);
                }
            } else if has(&document.name) {
                add("document", &document.file, &document.name);
            }
        }

        // The node's other files: the ones marked as something else, and the ones not marked at all.
        for file in list_files(node)? {
            if file.kind != "file" || file.role.as_deref() == Some("document") {
                continue;
            }
            let kind = file.role.as_deref().unwrap_or("file");
            let lines = if file.text && file.size <= MAX_SEARCHED_BYTES { lines_with(&read_text(&file.file)?, &wanted, 3) } else { Vec::new() };
            if !lines.is_empty() {
                for line in lines {
                    add(kind, &file.file, &line);
                }
            } else if has(&file.path) {
                add(kind, &file.file, &file.path);
            }
        }

        // The user's notes on files, documents and attachments (an email's own note is searched with the email).
        if let Some(Value::Object(notes)) = node.data.0.get("itemNotes") {
            for (path, note) in crate::json::js_order(notes.clone()) {
                if let Some(note) = note.as_str().filter(|n| has(n)) {
                    add("note", &crate::paths::join_tidy(&node.dir, &path), note);
                }
            }
        }

        for entry in read_emails(node)? {
            let email = &entry.email;
            let person = |p: &Value| format!("{} {}", p.get("name").and_then(Value::as_str).unwrap_or(""), p.get("address").and_then(Value::as_str).unwrap_or(""));
            let mut people = vec![person(email.get("from").unwrap_or(&Value::Null))];
            for key in ["to", "cc"] {
                people.extend(email.get(key).and_then(Value::as_array).map(|all| all.iter().map(person).collect::<Vec<_>>()).unwrap_or_default());
            }
            let body = join(&entry.dir, BODY_FILE);
            let lines = if exists(&body) { lines_with(&read_text(&body)?, &wanted, 3) } else { Vec::new() };
            if !lines.is_empty() {
                for line in lines {
                    add("email", &body, &line);
                }
            } else if has(&format!("{} {} {}", text(email, "subject"), people.join(" "), text(email, "note"))) {
                add("email", &body, text(email, "subject"));
            }
            for a in attachments_of(email) {
                let (file, name) = (a.get("file").and_then(Value::as_str).unwrap_or(""), a.get("name").and_then(Value::as_str).unwrap_or(""));
                if !file.is_empty() && has(name) {
                    add("attachment", &crate::paths::join_tidy(&entry.dir, file), name);
                }
            }
        }

        match meetings {
            Some(meetings) => {
                for r in resolved_links(node, meetings)? {
                    let m = r.meeting.as_ref();
                    let folder = m.map(|m| m.folder.as_str()).unwrap_or_else(|| text(&r.link, "folder"));
                    let names = [text(&r.link, "folder"), text(&r.link, "title"), text(&r.link, "note"), m.map(|m| m.folder.as_str()).unwrap_or(""), m.and_then(Meeting::subject).unwrap_or("")];
                    if names.iter().any(|t| has(t)) {
                        add("meeting", m.map(|m| m.path.as_str()).unwrap_or_else(|| text(&r.link, "folder")), folder);
                    }
                    if let Some(m) = m.filter(|_| transcripts)
                        && let (Some(said), Some(transcript)) = (transcript_text(m)?, m.transcript()) {
                            for line in lines_with(&said, &wanted, 3) {
                                add("transcript", transcript, &line);
                            }
                        }
                }
            }
            None => {
                for (_, link) in read_links(node)? {
                    if [text(&link, "folder"), text(&link, "title"), text(&link, "note")].iter().any(|t| has(t)) {
                        add("meeting", text(&link, "folder"), text(&link, "folder"));
                    }
                }
            }
        }
    }
    Ok(hits)
}

/// Folders among a node's emails that hold no email.
fn broken_email_dirs(node: &TreeNode) -> Result<Vec<String>> {
    let base = join(&node.dir, EMAILS_DIR);
    Ok(list_dirs(&base)?.into_iter().map(|name| join(&base, &name)).filter(|dir| !exists(&join(dir, EMAIL_FILE))).collect())
}

/// Attachments an email says it has saved whose files are not there.
fn missing_attachment_files(node: &TreeNode) -> Result<Vec<String>> {
    let mut out = Vec::new();
    for entry in read_emails(node)? {
        for a in attachments_of(&entry.email) {
            if let Some(file) = a.get("file").and_then(Value::as_str).filter(|f| !f.is_empty()) {
                let path = crate::paths::join_tidy(&entry.dir, file);
                if !exists(&path) {
                    out.push(path);
                }
            }
        }
    }
    Ok(out)
}

pub fn check(tree: &Tree, meetings: &[Meeting]) -> Result<Vec<Value>> {
    let mut problems = Vec::new();
    let mut add = |problem: &str, node: &str, detail: String| problems.push(json!({ "problem": problem, "node": node, "detail": detail }));
    // The ids in the order they are first met, each with its nodes.
    let mut ids: Vec<(&str, Vec<&TreeNode>)> = Vec::new();
    for node in &tree.all {
        match ids.iter_mut().find(|(id, _)| *id == node.data.id()) {
            Some((_, nodes)) => nodes.push(node),
            None => ids.push((node.data.id(), vec![node])),
        }
    }
    for (id, nodes) in &ids {
        if nodes.len() > 1 {
            for node in nodes {
                let others = nodes.iter().filter(|n| !std::ptr::eq(**n, *node)).map(|n| n.path.as_str()).collect::<Vec<_>>().join(", ");
                add("duplicate-id", &node.path, format!("@{id} is also used by {others}"));
            }
        }
    }
    for mount in &tree.mounts {
        if !mount.present {
            add("top-level-folder-missing", basename(&mount.dir), mount.dir.clone());
        }
    }
    for node in &tree.all {
        for reference in node.data.refs() {
            if !ids.iter().any(|(id, _)| *id == reference.to) {
                add("reference-to-missing-node", &node.path, format!("@{}", reference.to));
            }
        }
        for r in resolved_links(node, meetings)? {
            match r.state {
                LinkState::Missing => add("meeting-missing", &node.path, text(&r.link, "folder").to_string()),
                LinkState::Ambiguous => add("meeting-ambiguous", &node.path, format!("{}: {}", text(&r.link, "folder"), r.candidates.join(", "))),
                LinkState::Ok => {}
            }
        }
        for dir in broken_email_dirs(node)? {
            add("email-folder-without-email-json", &node.path, dir);
        }
        for file in missing_attachment_files(node)? {
            add("attachment-file-missing", &node.path, file);
        }
    }
    Ok(problems)
}
