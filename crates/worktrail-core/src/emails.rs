//! Port of src/emails.ts — the emails saved in a node: copies of messages of the mailbox with their attachments,
//! made through the mail command (the `Mail` port). The mailbox is only read here, with one exception the user
//! asked for upstream (P-082): `draft_with_files` adds a draft.
//!
//! An email is kept as the JSON object its file holds, so that what this program does not know in it survives.

use crate::annotations::note_of;
use crate::brand;
use crate::disclaimers::{body_hash, body_start, find_disclaimers, remove_lines};
use crate::errors::{Error, Result};
use crate::hash::sha256_hex;
use crate::json::{read_object, write_json};
use crate::paths::{basename, dirname, exists, is_absolute, join, join_tidy, relative};
use crate::ports::{Mail, MailFailure};
use crate::store::{Cx, EMAILS_DIR, TreeNode, list_dirs, to_trash};
use crate::text::{compare, encode_uri, js_re, js_trim, nfc, norm, safe_name, utf16_len, utf16_slice};
use serde_json::{Value, json};
use worktrail_contract::Object;

pub const EMAIL_FILE: &str = "email.json";
pub const BODY_FILE: &str = "body.md";
/// body.md as it was saved, kept when disclaimers are removed from it.
pub const ORIGINAL_BODY_FILE: &str = "body.original.md";
pub const ATTACHMENTS_DIR: &str = "attachments";

pub struct EmailEntry {
    pub dir: String,
    pub email: Object,
}

/// Port of `fileFrom` for a path written from the email's folder: one Unicode form, "/" between the parts, and
/// through the folder itself when the path left it and came back ("../<the email's folder>/attachments/x", which
/// a path in another Unicode form than the folder's once gave: upstream's P-188).
fn tidy_path(dir: &str, path: &str) -> String {
    let dir = nfc(dir);
    crate::paths::relative(&dir, &crate::paths::join_tidy(&dir, &nfc(path))).split(crate::paths::SEP).collect::<Vec<_>>().join("/")
}

/// Reads the attachments' paths in the form `fileFrom` gives; the next write of the email keeps it.
fn tidy_files(dir: &str, mut email: Object) -> Object {
    if let Some(Value::Array(attachments)) = email.get_mut("attachments") {
        for attachment in attachments {
            for key in ["file", "removedFile"] {
                if let Some(path) = attachment.get(key).and_then(Value::as_str).filter(|p| !p.is_empty()).map(|p| tidy_path(dir, p)) {
                    attachment[key] = Value::String(path);
                }
            }
        }
    }
    email
}

pub fn read_emails(node: &TreeNode) -> Result<Vec<EmailEntry>> {
    let base = join(&node.dir, EMAILS_DIR);
    let mut out = Vec::new();
    for name in list_dirs(&base)? {
        let dir = join(&base, &name);
        let file = join(&dir, EMAIL_FILE);
        if exists(&file) {
            out.push(EmailEntry { email: tidy_files(&dir, read_object(&file)?), dir });
        }
    }
    Ok(out)
}

pub fn count_emails(node: &TreeNode) -> Result<usize> {
    let base = join(&node.dir, EMAILS_DIR);
    Ok(list_dirs(&base)?.into_iter().filter(|name| exists(&join(&join(&base, name), EMAIL_FILE))).count())
}

pub fn saved_file(attachment: &Value) -> Option<&str> {
    attachment.get("file").and_then(Value::as_str).filter(|file| !file.is_empty())
}

/// Writes the "Attachments" line of the email's text again, from the attachments that are saved now.
fn refresh_attachment_line(dir: &str, email: &Object) -> Result<()> {
    let file = join(dir, BODY_FILE);
    if !exists(&file) {
        return Ok(());
    }
    let text = String::from_utf8_lossy(&std::fs::read(&file)?).into_owned();
    let Some(cut) = text.find("\n\n---\n") else {
        return Ok(());
    };
    let mut lines: Vec<String> = text[..cut].split('\n').filter(|l| !l.starts_with("- Attachments: ")).map(str::to_string).collect();
    let saved: Vec<String> = email
        .get("attachments")
        .and_then(Value::as_array)
        .map(|all| all.iter().filter_map(|a| Some(format!("[{}]({})", a.get("name").and_then(Value::as_str).unwrap_or("undefined"), encode_uri(saved_file(a)?)))).collect())
        .unwrap_or_default();
    if !saved.is_empty() {
        lines.push(format!("- Attachments: {}", saved.join(", ")));
    }
    std::fs::write(&file, lines.join("\n") + &text[cut..])?;
    Ok(())
}

/// A file that came back from the trash to an email's attachments is one of its attachments again.
pub fn attachment_restored(target: &str) -> Result<bool> {
    let holder = dirname(target);
    let dir = dirname(&holder);
    let file = join(&dir, EMAIL_FILE);
    if basename(&holder) != ATTACHMENTS_DIR || !exists(&file) {
        return Ok(false);
    }
    let mut email = tidy_files(&dir, read_object(&file)?);
    // Port of `fileFrom(dir, target)`.
    let rel = nfc(&format!("{}/{}", basename(&holder), basename(target)));
    let found = email.get_mut("attachments").and_then(Value::as_array_mut).and_then(|all| {
        all.iter_mut().find(|a| saved_file(a).is_none() && a.get("removedFile").and_then(Value::as_str) == Some(rel.as_str()))
    });
    let Some(Value::Object(attachment)) = found else {
        return Ok(false);
    };
    attachment.insert("file".to_string(), Value::String(rel));
    attachment.shift_remove("removedFile");
    write_json(&file, &email)?;
    refresh_attachment_line(&dir, &email)?;
    Ok(true)
}

/// Two paths to the same place, whatever Unicode form each is in.
pub fn same_path(a: &str, b: &str) -> bool {
    nfc(a) == nfc(b)
}

pub struct AttachmentRemoved {
    pub name: Value,
    /// The subject of its email.
    pub email: Value,
    pub moved_to: String,
}

/// Moves saved attachments, given by their path (absolute, or from the node's folder), to the trash. Their email
/// keeps their names and where each file was, so `trash restore` brings them back as they were.
pub fn remove_attachments(cx: &Cx, node: &TreeNode, files: &[String], trash_root: &str) -> Result<Vec<AttachmentRemoved>> {
    let mut emails = read_emails(node)?;
    let mut paths: Vec<String> = Vec::new();
    for file in files {
        let path = if is_absolute(file) { file.clone() } else { join_tidy(&node.dir, file) };
        if !paths.contains(&path) {
            paths.push(path);
        }
    }
    // (email, attachment, the file) for each, all found before anything moves.
    let mut found: Vec<(usize, usize, String)> = Vec::new();
    for path in &paths {
        let hit = emails.iter().enumerate().find_map(|(e, entry)| {
            let attachments = entry.email.get("attachments")?.as_array()?;
            let a = attachments.iter().position(|a| saved_file(a).is_some_and(|file| same_path(&join_tidy(&entry.dir, file), path)))?;
            Some((e, a, join_tidy(&entry.dir, saved_file(&attachments[a])?)))
        });
        match hit {
            Some(hit) => found.push(hit),
            None => return Err(Error::not_found(format!("\"{}\" has no saved attachment \"{}\".", node.path, relative(&node.dir, path)))),
        }
    }
    let mut moved = Vec::new();
    let mut touched: Vec<usize> = Vec::new();
    for (e, a, path) in found {
        let moved_to = if exists(&path) { to_trash(cx, trash_root, &path)? } else { String::new() };
        let entry = &mut emails[e];
        let subject = entry.email.get("subject").cloned().unwrap_or(Value::Null);
        if let Some(Value::Object(attachment)) = entry.email.get_mut("attachments").and_then(Value::as_array_mut).and_then(|all| all.get_mut(a)) {
            let file = attachment.get("file").cloned().unwrap_or(Value::Null);
            attachment.insert("removedFile".to_string(), file);
            attachment.insert("file".to_string(), Value::Null);
            moved.push(AttachmentRemoved { name: attachment.get("name").cloned().unwrap_or(Value::Null), email: subject, moved_to });
        }
        if !touched.contains(&e) {
            touched.push(e);
        }
    }
    for e in touched {
        write_json(&join(&emails[e].dir, EMAIL_FILE), &emails[e].email)?;
        refresh_attachment_line(&emails[e].dir, &emails[e].email)?;
    }
    Ok(moved)
}

/* ---------- the mail command ---------- */

/// The mail command as an operation uses it: the port, and the program the setting names.
pub struct Mailer<'a> {
    pub port: &'a dyn Mail,
    pub command: String,
}

fn text_args(args: &[&str]) -> Vec<String> {
    args.iter().map(|a| a.to_string()).collect()
}

/// What the command said went wrong: the message of its JSON error, else its error text as it is.
fn failure_text(stderr: &str, code: Option<i32>) -> String {
    if let Ok(parsed) = serde_json::from_str::<Value>(stderr)
        && let Some(message) = parsed.get("error").and_then(|e| e.get("message")).and_then(Value::as_str).filter(|m| !m.is_empty()) {
            return message.to_string();
        }
    match js_trim(stderr) {
        "" => match code {
            Some(code) => format!("it ended with code {code}"),
            None => "it ended with code null".to_string(), // upstream's words when a signal ended it
        },
        text => text.to_string(),
    }
}

impl Mailer<'_> {
    fn not_found(&self) -> Error {
        Error::new("mail", format!("Mail command not found: {} ({}).", self.command, brand::env("MAIL_COMMAND")))
    }

    fn failed(&self, args: &[String], message: &str) -> Error {
        let part = |i: usize| args.get(i).map(String::as_str).unwrap_or("");
        Error::new("mail", format!("{} {} {} failed: {message}", self.command, part(0), part(1)))
    }

    /// Runs the mail command and returns its JSON output. Upstream's `mail` and `mailWith`.
    pub fn json_with(&self, args: &[String], input: Option<&str>, cancellable: bool) -> Result<Value> {
        let run = match self.port.run(&self.command, args, input, cancellable) {
            Ok(run) => run,
            Err(MailFailure::NotFound) => return Err(self.not_found()),
            Err(MailFailure::Other(why)) => return Err(self.failed(args, &why)),
        };
        if run.code != Some(0) {
            return Err(self.failed(args, &failure_text(&run.stderr, run.code)));
        }
        match serde_json::from_str::<Value>(&run.stdout) {
            Ok(value) => Ok(crate::json::js_ordered(value)),
            Err(_) => Err(self.failed(args, "its answer was not JSON")),
        }
    }

    pub fn json(&self, args: &[String]) -> Result<Value> {
        self.json_with(args, None, false)
    }

    /// Runs the mail command for what prints nothing useful (opening something in M365Mail). Upstream's
    /// `mailRaw`: the error text is given as it is.
    pub fn raw(&self, args: &[String]) -> Result<()> {
        match self.raw_text(args) {
            Ok(()) => Ok(()),
            Err(None) => Err(self.not_found()),
            Err(Some(why)) => Err(Error::new("mail", format!("{} {} failed: {why}", self.command, args.iter().take(2).cloned().collect::<Vec<_>>().join(" ")))),
        }
    }

    /// Runs it and gives only why it failed (none: there is no such program).
    fn raw_text(&self, args: &[String]) -> std::result::Result<(), Option<String>> {
        match self.port.run(&self.command, args, None, false) {
            Ok(run) if run.code == Some(0) => Ok(()),
            Ok(run) => Err(Some(match js_trim(&run.stderr) {
                "" => failure_text("", run.code),
                text => text.to_string(),
            })),
            Err(MailFailure::NotFound) => Err(None),
            Err(MailFailure::Other(why)) => Err(Some(why)),
        }
    }
}

/* ---------- reading values as JavaScript does ---------- */

pub fn text_of<'a>(object: &'a Value, key: &str) -> Option<&'a str> {
    object.get(key).and_then(Value::as_str)
}

/// `value ?? null`.
fn or_null(object: &Value, key: &str) -> Value {
    object.get(key).cloned().unwrap_or(Value::Null)
}

/// Whether JavaScript takes the value as true in a condition.
pub fn truthy(value: Option<&Value>) -> bool {
    match value {
        None | Some(Value::Null) => false,
        Some(Value::Bool(b)) => *b,
        Some(Value::String(s)) => !s.is_empty(),
        Some(Value::Number(n)) => n.as_f64().is_some_and(|n| n != 0.0 && !n.is_nan()),
        Some(_) => true,
    }
}

fn list_of<'a>(object: &'a Value, key: &str) -> &'a [Value] {
    object.get(key).and_then(Value::as_array).map(Vec::as_slice).unwrap_or(&[])
}

/// A copy of the key when the object has it: a key it lacks is left out, as `JSON.stringify` leaves `undefined`.
fn copy(out: &mut Object, from: &Object, key: &str) {
    if let Some(value) = from.get(key) {
        out.insert(key.to_string(), value.clone());
    }
}

pub fn attachments_of(email: &Object) -> &[Value] {
    email.get("attachments").and_then(Value::as_array).map(Vec::as_slice).unwrap_or(&[])
}

pub fn attachments_mut(email: &mut Object) -> &mut [Value] {
    match email.get_mut("attachments") {
        Some(Value::Array(all)) => all.as_mut_slice(),
        _ => &mut [],
    }
}

pub fn save_email(entry: &EmailEntry) -> Result<()> {
    write_json(&join(&entry.dir, EMAIL_FILE), &entry.email)
}

/* ---------- saving ---------- */

/// The same message keeps this key when Outlook moves it (its id changes then).
pub fn email_key(message: &Value) -> String {
    let conversation = text_of(message, "conversationId").filter(|c| !c.is_empty());
    let sent = text_of(message, "sent").filter(|s| !s.is_empty());
    let text = match (conversation, sent) {
        (Some(conversation), Some(sent)) => format!("{conversation}|{sent}|{}", norm(message.get("from").and_then(|f| text_of(f, "address")).unwrap_or(""))),
        _ => text_of(message, "id").unwrap_or("undefined").to_string(),
    };
    sha256_hex(text.as_bytes())[..10].to_string()
}

fn person(p: Option<&Value>) -> String {
    let Some(p) = p.filter(|p| truthy(Some(p))) else { return String::new() };
    let (name, address) = (text_of(p, "name"), text_of(p, "address"));
    match (name.filter(|n| !n.is_empty()), address.filter(|a| !a.is_empty())) {
        (Some(name), Some(address)) => format!("{name} <{address}>"),
        _ => name.or(address).unwrap_or("").to_string(),
    }
}

fn attachment_links(email: &Object) -> Vec<String> {
    attachments_of(email).iter().filter_map(|a| Some(format!("[{}]({})", text_of(a, "name").unwrap_or("undefined"), encode_uri(saved_file(a)?)))).collect()
}

fn body_markdown(email: &Object, body: &str) -> String {
    let people = |key: &str| email.get(key).and_then(Value::as_array).map(|all| all.iter().map(|p| person(Some(p))).collect::<Vec<_>>().join("; ")).unwrap_or_default();
    let mut lines = vec![format!("# {}", text_of_object(email, "subject")), String::new(), format!("- From: {}", person(email.get("from"))), format!("- To: {}", people("to"))];
    if email.get("cc").and_then(Value::as_array).is_some_and(|cc| !cc.is_empty()) {
        lines.push(format!("- Cc: {}", people("cc")));
    }
    lines.push(format!("- Sent: {}", email.get("sent").and_then(Value::as_str).unwrap_or("")));
    let saved = attachment_links(email);
    if !saved.is_empty() {
        lines.push(format!("- Attachments: {}", saved.join(", ")));
    }
    format!("{}\n\n---\n\n{}\n", lines.join("\n"), js_trim(body))
}

fn text_of_object<'a>(object: &'a Object, key: &str) -> &'a str {
    object.get(key).and_then(Value::as_str).unwrap_or("")
}

/// A saved file's path from its email's folder, in one Unicode form (NFC) with "/" between its parts.
pub fn file_from(dir: &str, path: &str) -> String {
    relative(&nfc(dir), &nfc(path)).split(crate::paths::SEP).collect::<Vec<_>>().join("/")
}

pub struct AddOptions<'a> {
    pub thread: bool,
    pub attachments: bool,
    /// Names or ids; empty means every attachment.
    pub only: &'a [String],
    pub note: Option<&'a str>,
}

fn wanted(attachment: &Value, only: &[String]) -> bool {
    only.is_empty() || only.iter().any(|o| Some(o.as_str()) == text_of(attachment, "id") || norm(o) == norm(text_of(attachment, "name").unwrap_or("")))
}

fn subject_of(message: &Value) -> String {
    match text_of(message, "subject").map(js_trim).filter(|s| !s.is_empty()) {
        Some(subject) => subject.to_string(),
        None => "(no subject)".to_string(),
    }
}

fn with_saved(mut view: Object, already: bool, now: usize) -> Value {
    view.insert("alreadySaved".to_string(), json!(already));
    view.insert("attachmentsSavedNow".to_string(), json!(now));
    Value::Object(view)
}

fn save_one(cx: &Cx, mail: &Mailer, node: &TreeNode, message_id: &str, options: &AddOptions) -> Result<Value> {
    let message = mail.json(&text_args(&["messages", "get", message_id, "--format", "text"]))?;
    let offered = list_of(&message, "attachments");
    for name in options.only {
        if !options.thread && !offered.iter().any(|a| wanted(a, std::slice::from_ref(name))) {
            let names = offered.iter().map(|a| text_of(a, "name").unwrap_or("undefined")).collect::<Vec<_>>().join(", ");
            return Err(Error::not_found(format!("The message has no attachment \"{name}\". It has: {}.", if names.is_empty() { "none" } else { &names })));
        }
    }
    let key = email_key(&message);
    let existing = read_emails(node)?.into_iter().find(|e| text_of_object(&e.email, "key") == key);
    let base = join(&node.dir, EMAILS_DIR);
    let subject = subject_of(&message);
    let dir = match &existing {
        Some(entry) => entry.dir.clone(),
        None => {
            let when = text_of(&message, "sent").or(text_of(&message, "received")).map(str::to_string).unwrap_or_else(|| cx.now());
            let stamp = utf16_slice(&when, 0, 16).replacen('T', "-", 1).replacen(':', "", 1);
            let name = safe_name(&subject, 50);
            join(&base, &format!("{stamp}-{}-{key}", if name.is_empty() { "email" } else { &name }))
        }
    };
    let was_saved = existing.is_some();
    let mut email = match existing {
        Some(entry) => entry.email,
        None => {
            let mut email = Object::new();
            email.insert("key".into(), json!(key));
            email.insert("messageId".into(), or_null(&message, "id"));
            email.insert("conversationId".into(), or_null(&message, "conversationId"));
            email.insert("subject".into(), json!(subject));
            email.insert("from".into(), or_null(&message, "from"));
            email.insert("to".into(), message.get("to").cloned().unwrap_or_else(|| json!([])));
            email.insert("cc".into(), message.get("cc").cloned().unwrap_or_else(|| json!([])));
            email.insert("sent".into(), or_null(&message, "sent"));
            email.insert("received".into(), or_null(&message, "received"));
            email.insert("webLink".into(), or_null(&message, "webLink"));
            email.insert("protected".into(), message.get("protected").cloned().unwrap_or(json!(false)));
            let attachments: Vec<Value> = offered
                .iter()
                .map(|a| {
                    let mut one = Object::new();
                    if let Some(a) = a.as_object() {
                        copy(&mut one, a, "name");
                        copy(&mut one, a, "size");
                    }
                    one.insert("contentType".into(), or_null(a, "contentType"));
                    one.insert("kind".into(), or_null(a, "kind"));
                    one.insert("file".into(), Value::Null);
                    Value::Object(one)
                })
                .collect();
            email.insert("attachments".into(), Value::Array(attachments));
            email.insert("added".into(), json!(cx.now()));
            email
        }
    };
    if let Some(note) = options.note {
        email.insert("note".into(), json!(note));
    }
    if message.get("meetingRequest") == Some(&Value::Bool(true)) {
        email.insert("meetingRequest".into(), json!(true));
    }
    // An attachment the user removed comes back only when it is asked for by name.
    let to_fetch: Vec<&Value> = if options.attachments {
        let held = |a: &Value| {
            attachments_of(&email).iter().any(|s| s.get("name") == a.get("name") && (truthy(s.get("file")) || (truthy(s.get("removedFile")) && options.only.is_empty())))
        };
        offered.iter().filter(|a| wanted(a, options.only) && !held(a)).collect()
    } else {
        Vec::new()
    };
    std::fs::create_dir_all(&dir)?;
    let mut write = || -> Result<()> {
        if !to_fetch.is_empty() {
            let out = join(&dir, ATTACHMENTS_DIR);
            let mut args = text_args(&["attachments", "download", text_of(&message, "id").unwrap_or("undefined"), "--out", &out]);
            for a in &to_fetch {
                args.push("--id".to_string());
                args.push(text_of(a, "id").unwrap_or("undefined").to_string());
            }
            let saved = mail.json(&args)?;
            for file in saved.as_array().map(Vec::as_slice).unwrap_or(&[]) {
                let path = text_of(file, "path").unwrap_or("");
                let source = to_fetch.iter().find(|a| a.get("id") == file.get("id") && file.get("id").is_some());
                let name = source.and_then(|a| text_of(a, "name")).unwrap_or_else(|| basename(path)).to_string();
                if let Some(Value::Object(target)) = attachments_mut(&mut email).iter_mut().find(|s| text_of(s, "name") == Some(name.as_str())) {
                    target.insert("file".into(), json!(file_from(&dir, path)));
                    target.shift_remove("removedFile");
                }
            }
        }
        // A body the user has cleaned is not replaced by the mailbox's text again.
        if !truthy(email.get("cleaned")) {
            std::fs::write(join(&dir, BODY_FILE), body_markdown(&email, text_of(&message, "body").unwrap_or("")))?;
        }
        write_json(&join(&dir, EMAIL_FILE), &email)
    };
    if let Err(error) = write() {
        if !was_saved {
            let _ = std::fs::remove_dir_all(&dir);
        }
        return Err(error);
    }
    let fetched = to_fetch.len();
    Ok(with_saved(email_view(&EmailEntry { dir, email }, None), was_saved, fetched))
}

/// Saves a message (or its whole conversation) and its attachments under the node.
pub fn add_email(cx: &Cx, mail: &Mailer, node: &TreeNode, message_id: &str, options: &AddOptions) -> Result<Vec<Value>> {
    let mut ids = vec![message_id.to_string()];
    if options.thread {
        let thread = mail.json(&text_args(&["messages", "thread", message_id, "--format", "none"]))?;
        ids = list_of(&thread, "messages").iter().map(|m| text_of(m, "id").unwrap_or("undefined").to_string()).collect();
        if ids.is_empty() {
            return Err(Error::not_found("The conversation has no messages."));
        }
    }
    let mut saved = Vec::new();
    for id in ids {
        // A message the node already holds in full is not read from the mailbox again.
        let held = read_emails(node)?.into_iter().find(|e| text_of_object(&e.email, "messageId") == id && e.email.contains_key("messageId"));
        if let Some(mut held) = held {
            let complete = options.only.is_empty() && (!options.attachments || attachments_of(&held.email).iter().all(|a| truthy(a.get("file")) || truthy(a.get("removedFile"))));
            if complete {
                if let Some(note) = options.note {
                    held.email.insert("note".into(), json!(note));
                    save_email(&held)?;
                }
                saved.push(with_saved(email_view(&held, None), true, 0));
                continue;
            }
        }
        saved.push(save_one(cx, mail, node, &id, options)?);
    }
    Ok(saved)
}

/* ---------- finding and showing ---------- */

/// An email of the node from its key, its folder name, or a part of its subject or folder name.
pub fn find_email(node: &TreeNode, arg: &str) -> Result<EmailEntry> {
    let text = norm(arg);
    let emails = read_emails(node)?;
    let exact: Vec<usize> = (0..emails.len()).filter(|i| text_of_object(&emails[*i].email, "key") == text || norm(basename(&emails[*i].dir)) == text).collect();
    let part: Vec<usize> = (0..emails.len()).filter(|i| norm(basename(&emails[*i].dir)).contains(&text) || norm(text_of_object(&emails[*i].email, "subject")).contains(&text)).collect();
    let found = if exact.is_empty() { part } else { exact };
    match found.len() {
        0 => Err(Error::not_found(format!("\"{}\" has no email matching \"{arg}\".", node.path))),
        1 => Ok(emails.into_iter().nth(found[0]).expect("it is there")),
        _ => Err(Error::conflict(format!("\"{arg}\" matches several emails: {}.", found.iter().map(|i| basename(&emails[*i].dir)).collect::<Vec<_>>().join(", ")))),
    }
}

/// What an email says itself: its text without the heading the tool wrote and without what it quotes of
/// earlier ones.
pub fn email_own_text(entry: &EmailEntry) -> Result<String> {
    let file = join(&entry.dir, BODY_FILE);
    let whole = if exists(&file) { String::from_utf8_lossy(&std::fs::read(&file)?).into_owned() } else { String::new() };
    let text = match whole.find("\n---\n") {
        Some(rule) => &whole[rule + 5..],
        None => whole.as_str(),
    };
    // Where what an email quotes of earlier ones starts: the lines mail programs put above it.
    let quoted = js_re!(r"(?imR)^(?:>|-{2,}{S}*(?:Original|Forwarded) Message|_{8,}|From:{S}|Από:{S}|On .{5,90} wrote:|Στις .{5,90} έγραψε)");
    let own = match quoted.find(text) {
        Some(cut) => &text[..cut.start()],
        None => text,
    };
    let own = js_re!(r"[ \t]+\n").replace_all(own, "\n");
    let own = js_re!(r"\n{3,}").replace_all(&own, "\n\n");
    Ok(js_trim(&own).to_string())
}

/// What an email says itself, for judging it without reading it whole: the start of its text without what it
/// quotes (`preview`, white space squeezed) and how long that text is (`chars`).
pub fn email_preview(entry: &EmailEntry) -> Result<(String, usize)> {
    let own = email_own_text(entry)?;
    let squeezed = js_re!(r"{S}+").replace_all(&own, " ");
    let own = js_trim(&squeezed);
    Ok((utf16_slice(own, 0, 280), utf16_len(own)))
}

/// Hides saved emails from lists, or shows them again. A mark in email.json: nothing moves.
pub fn hide_emails(node: &TreeNode, entries: &mut [EmailEntry], hidden: bool) -> Result<Value> {
    for entry in entries.iter_mut() {
        if hidden {
            entry.email.insert("hidden".into(), json!(true));
        } else {
            entry.email.shift_remove("hidden");
        }
        save_email(entry)?;
    }
    Ok(json!({ "node": node.path, "hidden": hidden, "emails": entries.iter().map(|e| e.email.get("key").cloned().unwrap_or(Value::Null)).collect::<Vec<_>>() }))
}

/// With the node, each attachment carries the user's note on it.
pub fn email_view(entry: &EmailEntry, node: Option<&TreeNode>) -> Object {
    let EmailEntry { dir, email } = entry;
    let mut view = Object::new();
    for key in ["key", "subject", "from", "to", "cc", "sent", "conversationId", "messageId", "webLink"] {
        copy(&mut view, email, key);
    }
    view.insert("meetingRequest".into(), json!(email.get("meetingRequest") == Some(&Value::Bool(true))));
    for key in ["note", "cleaned", "mailFolder"] {
        view.insert(key.into(), email.get(key).cloned().unwrap_or(Value::Null));
    }
    view.insert("hidden".into(), json!(email.get("hidden") == Some(&Value::Bool(true))));
    view.insert("folder".into(), json!(dir));
    view.insert("body".into(), json!(join(dir, BODY_FILE)));
    let attachments: Vec<Value> = attachments_of(email)
        .iter()
        .map(|a| {
            let mut one = a.as_object().cloned().unwrap_or_default();
            let file = saved_file(a).map(|file| join_tidy(dir, file));
            let note = match (&file, node) {
                (Some(file), Some(node)) => note_of(node, file).map(Value::String).unwrap_or(Value::Null),
                _ => Value::Null,
            };
            one.insert("file".into(), file.map(Value::String).unwrap_or(Value::Null));
            one.insert("note".into(), note);
            Value::Object(one)
        })
        .collect();
    view.insert("attachments".into(), Value::Array(attachments));
    copy(&mut view, email, "added");
    view
}

/// Where an attachment of a saved email is filed: its own folder, else its email's.
pub fn attachment_folder(email: &Object, attachment: &Value) -> Value {
    match attachment.get("mailFolder") {
        Some(own) => own.clone(),
        None => email.get("mailFolder").cloned().unwrap_or(Value::Null),
    }
}

pub fn attachment_rows(node: &TreeNode) -> Result<Vec<Value>> {
    let mut rows = Vec::new();
    for EmailEntry { dir, email } in read_emails(node)? {
        for a in attachments_of(&email) {
            let Some(file) = saved_file(a).map(|file| join_tidy(&dir, file)) else { continue };
            let mut row = Object::new();
            row.insert("node".into(), json!(node.path));
            if let Some(a) = a.as_object() {
                copy(&mut row, a, "name");
                copy(&mut row, a, "size");
                copy(&mut row, a, "contentType");
            }
            let note = note_of(node, &file).map(Value::String).unwrap_or(Value::Null);
            row.insert("file".into(), json!(file));
            row.insert("note".into(), note);
            row.insert("mailFolder".into(), attachment_folder(&email, a));
            row.insert("ownFolder".into(), json!(a.get("mailFolder").is_some()));
            row.insert("document".into(), json!(a.get("document") == Some(&Value::Bool(true))));
            row.insert("archived".into(), json!(a.get("archived") == Some(&Value::Bool(true))));
            let mut of = Object::new();
            for key in ["key", "subject", "from", "sent"] {
                copy(&mut of, &email, key);
            }
            row.insert("email".into(), Value::Object(of));
            rows.push(Value::Object(row));
        }
    }
    Ok(rows)
}

/* ---------- the mailbox, read ---------- */

/// The day after the given time's day (yyyy-MM-dd, UTC).
fn day_after(time: &str) -> Result<String> {
    shift_day(time, 1)
}

/// The day `shift` days from the given time's day (yyyy-MM-dd, UTC).
pub fn shift_day(time: &str, shift: i64) -> Result<String> {
    let day: jiff::civil::Date = utf16_slice(time, 0, 10).parse().map_err(|_| Error::internal("Invalid time value"))?;
    let moved = day.checked_add(jiff::Span::new().days(shift)).map_err(|_| Error::internal("Invalid time value"))?;
    Ok(moved.to_string())
}

fn when_of(message: &Value) -> &str {
    text_of(message, "received").or(text_of(message, "sent")).unwrap_or("")
}

/// Messages of the mailbox that match the text (the mail command's search box syntax), newest first, at most
/// `top`. One search of the mailbox returns the newest few hundred at most; to go further back the search is run
/// again for what was received before the oldest day found, until `top` is reached or a search brings nothing
/// new. `skip`: nodes whose saved emails are left out.
pub fn search_mailbox(mail: &Mailer, text: &str, top: Option<u64>, skip: &[&TreeNode], after: Option<&str>) -> Result<Vec<Value>> {
    let want = top.unwrap_or(25) as usize;
    let (mut keys, mut ids) = (Vec::new(), Vec::new());
    for node in skip {
        for entry in read_emails(node)? {
            keys.push(text_of_object(&entry.email, "key").to_string());
            ids.push(entry.email.get("messageId").cloned().unwrap_or(Value::Null));
        }
    }
    let is_wanted = |m: &Value| !ids.contains(m.get("id").unwrap_or(&Value::Null)) && !keys.contains(&email_key(m));
    let mut seen: Vec<Value> = Vec::new();
    let mut kept = 0;
    let mut before: Option<String> = None;
    loop {
        let mut args = text_args(&["messages", "search", text, "--top", &want.min(250).to_string(), "--max", &want.min(5000).to_string()]);
        if let Some(before) = &before {
            args.extend(["--before".to_string(), before.clone()]);
        }
        if let Some(after) = after {
            args.extend(["--after".to_string(), after.to_string()]);
        }
        // When nothing matches, the mail command leaves `messages` out.
        let page = mail.json(&args)?;
        let messages = list_of(&page, "messages");
        let mut fresh = 0;
        for m in messages {
            if seen.iter().any(|s| s.get("id") == m.get("id")) {
                continue;
            }
            fresh += 1;
            seen.push(m.clone());
            if is_wanted(m) {
                kept += 1;
            }
        }
        let oldest = messages.iter().map(when_of).filter(|w| !w.is_empty()).min_by(|a, b| a.encode_utf16().cmp(b.encode_utf16()));
        let Some(oldest) = oldest.filter(|_| kept < want && !messages.is_empty()) else { break };
        // The oldest day may hold more than this search returned: it is searched again (before the day after
        // it); when that brings nothing new, the search moves on before that day.
        let next = day_after(oldest)?;
        before = Some(if fresh > 0 && Some(&next) != before.as_ref() { next } else { utf16_slice(oldest, 0, 10) });
    }
    let mut found: Vec<Value> = seen.into_iter().filter(|m| is_wanted(m)).collect();
    found.sort_by(|a, b| compare(when_of(b), when_of(a)));
    found.truncate(want);
    Ok(found
        .iter()
        .map(|m| {
            json!({
                "id": or_null(m, "id"),
                "subject": subject_of(m),
                "from": or_null(m, "from"),
                "received": m.get("received").filter(|v| !v.is_null()).or(m.get("sent")).cloned().unwrap_or(Value::Null),
                "hasAttachments": m.get("hasAttachments").filter(|v| !v.is_null()).cloned().unwrap_or(json!(false)),
                "folder": or_null(m, "folderPath"),
                "preview": m.get("preview").filter(|v| !v.is_null()).cloned().unwrap_or(json!("")),
                "conversationId": or_null(m, "conversationId"),
            })
        })
        .collect())
}

/// A message of the mailbox read without saving it: who, when, the attachments' names and the text, and the
/// nodes that already hold a copy of it.
pub fn peek_mailbox(mail: &Mailer, message_id: &str, nodes: &[TreeNode]) -> Result<Value> {
    let m = mail.json(&text_args(&["messages", "get", message_id, "--format", "text"]))?;
    let key = email_key(&m);
    let mut saved_in = Vec::new();
    for node in nodes {
        if read_emails(node)?.iter().any(|e| text_of_object(&e.email, "key") == key || (e.email.get("messageId") == m.get("id") && m.get("id").is_some())) {
            saved_in.push(json!({ "id": node.data.id(), "path": node.path, "title": node.data.title() }));
        }
    }
    let attachments: Vec<Value> = list_of(&m, "attachments")
        .iter()
        .map(|a| {
            let mut one = Object::new();
            if let Some(a) = a.as_object() {
                copy(&mut one, a, "name");
            }
            one.insert("size".into(), a.get("size").filter(|v| !v.is_null()).cloned().unwrap_or(json!(0)));
            one.insert("contentType".into(), or_null(a, "contentType"));
            Value::Object(one)
        })
        .collect();
    let or_empty = |key: &str| m.get(key).filter(|v| !v.is_null()).cloned().unwrap_or_else(|| json!([]));
    Ok(json!({
        "id": or_null(&m, "id"),
        "conversationId": or_null(&m, "conversationId"),
        "subject": subject_of(&m),
        "from": or_null(&m, "from"),
        "to": or_empty("to"),
        "cc": or_empty("cc"),
        "sent": or_null(&m, "sent"),
        "received": or_null(&m, "received"),
        "webLink": or_null(&m, "webLink"),
        "attachments": attachments,
        "text": m.get("body").filter(|v| !v.is_null()).cloned().unwrap_or(json!("")),
        "savedIn": saved_in,
    }))
}

/* ---------- disclaimers ---------- */

fn read_body(entry: &EmailEntry) -> Result<String> {
    Ok(String::from_utf8_lossy(&std::fs::read(join(&entry.dir, BODY_FILE))?).into_owned())
}

/// The disclaimers found in a saved email's text, with the lines of body.md they are on.
pub fn email_disclaimers(entry: &EmailEntry) -> Result<Value> {
    let text = if exists(&join(&entry.dir, BODY_FILE)) { read_body(entry)? } else { String::new() };
    let lines: Vec<&str> = text.split('\n').collect();
    let mut out = Object::new();
    for key in ["key", "subject", "from", "sent"] {
        copy(&mut out, &entry.email, key);
    }
    out.insert("cleaned".into(), entry.email.get("cleaned").cloned().unwrap_or(Value::Null));
    out.insert("hash".into(), json!(body_hash(&text)));
    out.insert("start".into(), json!(body_start(&lines)));
    out.insert("lines".into(), json!(lines));
    out.insert("parts".into(), Value::Array(find_disclaimers(&text)));
    Ok(Value::Object(out))
}

pub struct CleanWork {
    pub entry: EmailEntry,
    pub hash: String,
    /// First and last line of each part to cut.
    pub ranges: Vec<(u64, u64)>,
}

/// Fails when an email's text changed since `hash` or a range is not in its text; changes nothing.
pub fn check_clean(work: &[CleanWork]) -> Result<()> {
    let mut seen: Vec<&str> = Vec::new();
    for CleanWork { entry, hash, ranges } in work {
        let subject = text_of_object(&entry.email, "subject");
        if seen.contains(&entry.dir.as_str()) {
            return Err(Error::usage(format!("\"{subject}\" is in the plan twice.")));
        }
        seen.push(&entry.dir);
        let text = read_body(entry)?;
        if body_hash(&text) != *hash {
            return Err(Error::conflict(format!("The text of \"{subject}\" changed since its disclaimers were found. Find them again.")));
        }
        let lines: Vec<&str> = text.split('\n').collect();
        let start = body_start(&lines) as u64;
        for (from, to) in ranges {
            if *from < start || to < from || *to >= lines.len() as u64 {
                return Err(Error::usage(format!("Lines {from}-{to} are not in the text of \"{subject}\".")));
            }
        }
    }
    Ok(())
}

/// Removes the given lines from body.md. `hash` must be the one they were found with. The text as saved is kept
/// once in body.original.md.
pub fn clean_email(cx: &Cx, work: &mut CleanWork) -> Result<Object> {
    check_clean(std::slice::from_ref(work))?;
    let file = join(&work.entry.dir, BODY_FILE);
    let text = read_body(&work.entry)?;
    let original = join(&work.entry.dir, ORIGINAL_BODY_FILE);
    if !exists(&original) {
        std::fs::write(&original, &text)?;
    }
    let ranges: Vec<(usize, usize)> = work.ranges.iter().map(|(from, to)| (*from as usize, *to as usize)).collect();
    std::fs::write(&file, remove_lines(&text, &ranges))?;
    work.entry.email.insert("cleaned".into(), json!(cx.now()));
    save_email(&work.entry)?;
    let mut view = email_view(&work.entry, None);
    view.insert("removedLines".into(), json!(work.ranges.iter().map(|(from, to)| to - from + 1).sum::<u64>()));
    Ok(view)
}

/// Puts back the text as saved, before any disclaimer was removed.
pub fn restore_email(entry: &mut EmailEntry) -> Result<Object> {
    let original = join(&entry.dir, ORIGINAL_BODY_FILE);
    if !exists(&original) {
        return Err(Error::not_found(format!("\"{}\" has not been cleaned.", text_of_object(&entry.email, "subject"))));
    }
    std::fs::rename(&original, join(&entry.dir, BODY_FILE))?;
    entry.email.shift_remove("cleaned");
    save_email(entry)?;
    Ok(email_view(entry, None))
}

/* ---------- a draft with documents (`doc mail`) ---------- */

/// A new email with files attached, for the user to finish and send: a draft made in the mailbox by the mail
/// command and, unless `open` is false, opened in M365Mail's compose window. Nothing is sent.
pub fn draft_with_files(mail: &Mailer, files: &[String], to: &[String], subject: &str, open: bool) -> Result<Value> {
    if files.is_empty() {
        return Err(Error::usage("Name at least one document to attach."));
    }
    if let Some(missing) = files.iter().find(|file| !exists(file)) {
        return Err(Error::not_found(format!("No such file: {missing}")));
    }
    let mut args = text_args(&["drafts", "new", "--subject", subject]);
    for one in to {
        args.extend(["--to".to_string(), one.clone()]);
    }
    for file in files {
        args.extend(["--attach".to_string(), file.clone()]);
    }
    let draft = mail.json(&args)?;
    let id = or_null(&draft, "id");
    if open {
        let shown = id.as_str().unwrap_or("undefined").to_string();
        if let Err(why) = mail.raw_text(&text_args(&["open", "draft", &shown])) {
            let why = why.unwrap_or_else(|| "the mail command was not found".to_string());
            return Err(Error::new("mail", format!("The draft was made ({shown}) but could not be opened in M365Mail: {why}")));
        }
    }
    Ok(json!({ "draft": id, "subject": subject, "to": to, "attached": files.iter().map(|f| basename(f)).collect::<Vec<_>>(), "opened": open }))
}

/// Port of `emailWebLink`: the address that opens a saved email in Outlook on the web, or none when it has none.
/// The link kept when the email was saved names the message by the id it had then, and Outlook changes that id
/// when the message moves to another folder: the link is made again from the id the tool knows now. Only an
/// https address is given.
pub fn email_web_link(email: &Object) -> Option<String> {
    let link = email.get("webLink").filter(|l| crate::settings::truthy(l)).map(|l| crate::settings::js_string(Some(l)))?;
    let mut url = url::Url::parse(&link).ok()?;
    if url.scheme() != "https" {
        return None;
    }
    let id = email.get("messageId").and_then(Value::as_str).filter(|id| !id.is_empty());
    if let Some(id) = id.filter(|_| url.query_pairs().any(|(name, _)| name == "ItemID")) {
        // In the link the id is written with "/" and "+", where the mail command writes "-" and "_".
        let id = id.replace('-', "/").replace('_', "+");
        let mut set = false;
        let mut pairs: Vec<(String, String)> = Vec::new();
        for (name, value) in url.query_pairs() {
            if name == "ItemID" {
                if !set {
                    pairs.push((name.into_owned(), id.clone()));
                    set = true;
                }
            } else {
                pairs.push((name.into_owned(), value.into_owned()));
            }
        }
        url.query_pairs_mut().clear().extend_pairs(pairs);
    }
    Some(url.to_string())
}
