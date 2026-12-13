//! Port of src/outgoing.ts — emails written from a node (`mail draft / list / show / update / open / send`):
//! drafts made in the mailbox by the mail command, changed there, and sent. At the user's request upstream
//! (P-193) this is the one place where the tool sends: only a draft that was made from the node (kept in
//! `outgoing` of its `node.json`), only with `confirm`, and only when the draft is still what was shown
//! (`hash`). Files are attached only from the node itself: a document, a file of its folder, or a saved
//! attachment of one of its emails; never a path from elsewhere. Nothing in the mailbox is deleted, moved or
//! marked here.

use crate::brand::EXECUTABLE;
use crate::documents::read_documents;
use crate::emails::{Mailer, attachments_of, read_emails, same_path, saved_file, text_of};
use crate::errors::{Error, Result};
use crate::files::list_files;
use crate::hash::sha256_hex;
use crate::paths::{exists, is_absolute, is_dir, join_tidy};
use crate::store::{Cx, TreeNode, save_node};
use crate::text::{js_trim, nfc};
use serde_json::{Value, json};
use worktrail_contract::Object;

pub const KINDS: [&str; 4] = ["new", "reply", "reply-all", "forward"];

fn shown(person: &Value) -> String {
    let address = text_of(person, "address").unwrap_or("");
    match text_of(person, "name").filter(|name| !name.is_empty() && *name != address) {
        Some(name) => format!("{name} <{address}>"),
        None => address.to_string(),
    }
}

/// The draft as it is shown, with the hash of everything that would be sent.
fn view(node: &TreeNode, record: &Value, draft: &Value) -> Value {
    let people = |key: &str| draft.get(key).and_then(Value::as_array).map(|list| list.iter().map(shown).collect::<Vec<_>>()).unwrap_or_default();
    let attachments: Vec<Value> = draft
        .get("attachments")
        .and_then(Value::as_array)
        .map(|all| {
            all.iter()
                .map(|a| {
                    let mut one = Object::new();
                    if let Some(name) = a.get("name") {
                        one.insert("name".into(), name.clone());
                    }
                    one.insert("size".into(), a.get("size").filter(|v| !v.is_null()).cloned().unwrap_or(json!(0)));
                    Value::Object(one)
                })
                .collect()
        })
        .unwrap_or_default();
    let subject = draft.get("subject").filter(|v| !v.is_null()).cloned().unwrap_or(json!(""));
    let text = draft.get("authored").filter(|v| !v.is_null()).cloned().unwrap_or(json!(""));
    let mut content = Object::new();
    content.insert("subject".into(), subject.clone());
    content.insert("to".into(), json!(people("to")));
    content.insert("cc".into(), json!(people("cc")));
    content.insert("bcc".into(), json!(people("bcc")));
    content.insert("attachments".into(), json!(attachments));
    content.insert("text".into(), text.clone());
    content.insert("body".into(), draft.get("body").cloned().unwrap_or(Value::Null));
    let whole = draft.get("body").and_then(Value::as_str).unwrap_or("");
    let written = js_trim(text.as_str().unwrap_or(""));
    let below = match if written.is_empty() { Some(0) } else { whole.find(written) } {
        Some(start) => &whole[start + written.len()..],
        None => whole,
    };
    let hash = sha256_hex(serde_json::to_string(&content).expect("it is JSON").as_bytes())[..16].to_string();
    let mut out = Object::new();
    out.insert("node".into(), json!(node.path));
    if let Some(id) = draft.get("id") {
        out.insert("draft".into(), id.clone());
    }
    if let Some(kind) = record.get("kind") {
        out.insert("kind".into(), kind.clone());
    }
    for key in ["subject", "to", "cc", "bcc", "attachments", "text"] {
        out.insert(key.into(), content[key].clone());
    }
    out.insert("below".into(), json!(js_trim(below)));
    out.insert("quotesOriginal".into(), json!(draft.get("hasQuotedOriginal") == Some(&Value::Bool(true))));
    out.insert("warnings".into(), draft.get("warnings").filter(|v| !v.is_null()).cloned().unwrap_or_else(|| json!([])));
    if let Some(made) = record.get("made") {
        out.insert("made".into(), made.clone());
    }
    out.insert("sent".into(), record.get("sent").cloned().unwrap_or(Value::Null));
    out.insert("hash".into(), json!(hash));
    Value::Object(out)
}

fn outgoing(node: &TreeNode) -> Vec<Value> {
    node.data.0.get("outgoing").and_then(Value::as_array).cloned().unwrap_or_default()
}

fn subject_of(record: &Value) -> &str {
    text_of(record, "subject").unwrap_or("undefined")
}

/// A draft that was made from this node; with `for_change`, one that is not sent yet. Its place in `outgoing`.
fn recorded(node: &TreeNode, id: &str, for_change: bool) -> Result<(usize, Value)> {
    let all = outgoing(node);
    let Some(at) = all.iter().position(|o| text_of(o, "draft") == Some(id)) else {
        return Err(Error::not_found(format!(
            "\"{}\" has no draft \"{id}\". Only drafts made from the node ({EXECUTABLE} mail draft) are shown, changed or sent; see: {EXECUTABLE} mail list",
            node.path
        )));
    };
    let record = all[at].clone();
    if for_change
        && let Some(sent) = record.get("sent") {
            return Err(Error::conflict(format!("\"{}\" was sent on {}.", subject_of(&record), sent.as_str().unwrap_or("null"))));
        }
    Ok((at, record))
}

/// A file the node may send: a document by its name, a file of its folder by its path from there, a saved
/// attachment as "<email key>/<name>", or the full path of one of these. Nothing else on disk can be attached.
pub fn attachable(node: &TreeNode, given: &str) -> Result<String> {
    // (file, label)
    let mut offered: Vec<(String, String)> = read_documents(node)?.into_iter().map(|d| (d.file, d.name)).collect();
    offered.extend(list_files(node)?.into_iter().filter(|f| f.kind == "file").map(|f| (f.file, f.path)));
    for entry in read_emails(node)? {
        for a in attachments_of(&entry.email) {
            if let Some(file) = saved_file(a) {
                offered.push((join_tidy(&entry.dir, file), format!("{}/{}", text_of(&Value::Object(entry.email.clone()), "key").unwrap_or("undefined"), text_of(a, "name").unwrap_or("undefined"))));
            }
        }
    }
    let wanted = nfc(given);
    let found = if is_absolute(given) { offered.iter().find(|(file, _)| same_path(file, given)) } else { offered.iter().find(|(_, label)| nfc(label) == wanted) };
    let Some((file, label)) = found else {
        return Err(Error::not_found(format!(
            "\"{}\" has no document, file or saved attachment \"{given}\". A file is attached only from the node: a document by its name, a file by its path from the node's folder, a saved attachment as \"<email key>/<name>\".",
            node.path
        )));
    };
    if !exists(file) || is_dir(file) {
        return Err(Error::not_found(format!("\"{label}\" is not a file on disk.")));
    }
    Ok(file.clone())
}

/// The message a reply or a forward is made of: a saved email of the node by its key, else a message id of the
/// mailbox.
fn original(node: &TreeNode, reference: &str) -> Result<String> {
    let saved = read_emails(node)?.into_iter().find(|e| e.email.get("key").and_then(Value::as_str) == Some(reference));
    Ok(saved.and_then(|e| e.email.get("messageId").and_then(Value::as_str).map(str::to_string)).unwrap_or_else(|| reference.to_string()))
}

#[derive(Default)]
pub struct DraftOptions {
    pub to: Vec<String>,
    pub cc: Vec<String>,
    pub bcc: Vec<String>,
    pub subject: Option<String>,
    /// The text written for this email (plain text; an empty line starts a paragraph).
    pub text: Option<String>,
    pub attach: Vec<String>,
}

/// The arguments that say what a draft holds: the same for a new one and for a change.
fn changes(node: &TreeNode, options: &DraftOptions) -> Result<Vec<String>> {
    let files = options.attach.iter().map(|given| attachable(node, given)).collect::<Result<Vec<_>>>()?;
    let mut out = Vec::new();
    for (flag, list) in [("--to", &options.to), ("--cc", &options.cc), ("--bcc", &options.bcc)] {
        for one in list {
            out.extend([flag.to_string(), one.clone()]);
        }
    }
    if let Some(subject) = &options.subject {
        out.extend(["--subject".to_string(), subject.clone()]);
    }
    for file in files {
        out.extend(["--attach".to_string(), file]);
    }
    if options.text.is_some() {
        out.extend(["--body-file".to_string(), "-".to_string()]);
    }
    Ok(out)
}

/// Makes a draft in the mailbox and keeps its id in the node. Nothing is sent.
pub fn make_draft(cx: &Cx, mail: &Mailer, node: &mut TreeNode, kind: &str, of: Option<&str>, options: &DraftOptions, open: bool) -> Result<Value> {
    if !KINDS.contains(&kind) {
        return Err(Error::usage(format!("A draft is one of: {}.", KINDS.join(", "))));
    }
    if kind == "new" && of.is_some() {
        return Err(Error::usage("A new email is not made of another one."));
    }
    if kind != "new" && of.is_none() {
        return Err(Error::usage(format!("Name the email to {}.", if kind == "forward" { "forward" } else { "reply to" })));
    }
    if kind == "new" && options.subject.is_none() {
        return Err(Error::usage("A new email needs --subject."));
    }
    let what = changes(node, options)?;
    let mut call = vec!["drafts".to_string(), kind.to_string()];
    if let Some(of) = of {
        call.push(original(node, of)?);
    }
    call.extend(what);
    let made = mail.json_with(&call, Some(options.text.as_deref().unwrap_or("")), false)?;
    let id = text_of(&made, "id").unwrap_or("undefined").to_string();
    let mut record = Object::new();
    if let Some(id) = made.get("id") {
        record.insert("draft".into(), id.clone());
    }
    record.insert("kind".into(), json!(kind));
    record.insert("subject".into(), made.get("subject").filter(|v| !v.is_null()).cloned().unwrap_or_else(|| json!(options.subject.clone().unwrap_or_default())));
    record.insert("made".into(), json!(cx.now()));
    let mut all = outgoing(node);
    all.push(Value::Object(record));
    node.data.set("outgoing", Value::Array(all));
    save_node(cx, node)?;
    if open {
        mail.raw(&["open".to_string(), "draft".to_string(), id.clone()])?;
    }
    let mut shown = show_draft(mail, node, &id)?;
    shown["opened"] = json!(open);
    Ok(shown)
}

/// The drafts made from the node and the emails sent from it, newest first. The mailbox is not asked.
pub fn list_drafts(node: &TreeNode) -> Vec<Value> {
    outgoing(node)
        .iter()
        .rev()
        .map(|o| {
            let mut row = Object::new();
            row.insert("node".into(), json!(node.path));
            for key in ["draft", "kind", "subject", "made"] {
                if let Some(value) = o.get(key) {
                    row.insert(key.into(), value.clone());
                }
            }
            row.insert("sent".into(), o.get("sent").cloned().unwrap_or(Value::Null));
            Value::Object(row)
        })
        .collect()
}

/// The draft as it is in the mailbox now.
pub fn show_draft(mail: &Mailer, node: &TreeNode, id: &str) -> Result<Value> {
    let (_, record) = recorded(node, id, false)?;
    if let Some(sent) = record.get("sent") {
        return Err(Error::conflict(format!("\"{}\" was sent on {}; it is no longer a draft.", subject_of(&record), sent.as_str().unwrap_or("null"))));
    }
    let draft = mail.json(&["drafts".to_string(), "get".to_string(), id.to_string(), "--full".to_string()])?;
    Ok(view(node, &record, &draft))
}

/// Changes a draft made from the node: recipients (the lists given replace the ones there), subject, text, files.
pub fn update_draft(cx: &Cx, mail: &Mailer, node: &mut TreeNode, id: &str, options: &DraftOptions, detach: &[String]) -> Result<Value> {
    let (at, _) = recorded(node, id, true)?;
    let what = changes(node, options)?;
    if what.is_empty() && detach.is_empty() {
        return Err(Error::usage("Say what to change: --recipient, --cc, --bcc, --subject, --body, --attach or --detach."));
    }
    if !what.is_empty() {
        let mut call = vec!["drafts".to_string(), "update".to_string(), id.to_string()];
        call.extend(what);
        mail.json_with(&call, Some(options.text.as_deref().unwrap_or("")), false)?;
    }
    if !detach.is_empty() {
        let mut call = vec!["drafts".to_string(), "detach".to_string(), id.to_string()];
        call.extend(detach.iter().cloned());
        mail.json(&call)?;
    }
    if let Some(subject) = &options.subject {
        let mut all = outgoing(node);
        all[at]["subject"] = json!(subject);
        node.data.set("outgoing", Value::Array(all));
        save_node(cx, node)?;
    }
    show_draft(mail, node, id)
}

/// Opens the draft in M365Mail's compose window, for the user to read, finish or send by hand.
pub fn open_draft(mail: &Mailer, node: &TreeNode, id: &str) -> Result<Value> {
    let (_, record) = recorded(node, id, true)?;
    mail.raw(&["open".to_string(), "draft".to_string(), id.to_string()])?;
    Ok(json!({ "opened": id, "subject": record.get("subject").cloned().unwrap_or(Value::Null) }))
}

/// Sends a draft made from the node, when it is still what `hash` was taken of. The mail command waits out its
/// undo-send delay first; stopping this program in that time cancels the send and the draft stays.
pub fn send_draft(cx: &Cx, mail: &Mailer, node: &mut TreeNode, id: &str, hash: Option<&str>, confirm: bool) -> Result<Value> {
    let (at, _) = recorded(node, id, true)?;
    if !confirm {
        return Err(Error::usage("Sending needs --confirm: it says that the user read the email and approved sending it."));
    }
    let Some(hash) = hash else {
        return Err(Error::usage(format!("Sending needs --hash, the hash `{EXECUTABLE} mail show` gave for the draft the user approved.")));
    };
    let before = show_draft(mail, node, id)?;
    let subject = before["subject"].as_str().unwrap_or("undefined").to_string();
    if before["hash"].as_str() != Some(hash) {
        return Err(Error::conflict(format!("The draft \"{subject}\" changed since it was shown, so it was not sent. Show it again ({EXECUTABLE} mail show) and ask again.")));
    }
    let count = |key: &str| before[key].as_array().map(Vec::len).unwrap_or(0);
    if count("to") + count("cc") + count("bcc") == 0 {
        return Err(Error::usage(format!("The draft \"{subject}\" has no recipient.")));
    }
    let answer = mail.json_with(&["drafts".to_string(), "send".to_string(), id.to_string(), "--confirm".to_string()], None, true)?;
    if answer.get("sent").is_none() {
        return Ok(json!({ "node": node.path, "draft": id, "subject": before["subject"], "sent": false, "cancelled": true }));
    }
    let when = cx.now();
    let mut all = outgoing(node);
    all[at]["sent"] = json!(when);
    node.data.set("outgoing", Value::Array(all));
    save_node(cx, node)?;
    let names: Vec<Value> = before["attachments"].as_array().map(|all| all.iter().map(|a| a.get("name").cloned().unwrap_or(Value::Null)).collect()).unwrap_or_default();
    Ok(json!({ "node": node.path, "draft": id, "subject": before["subject"], "sent": true, "at": when, "to": before["to"], "cc": before["cc"], "bcc": before["bcc"], "attachments": names }))
}
