//! Port of src/mailboxFolder.ts — a node's mailbox folder: the folder of the user's mailbox that gathers the
//! node's emails (`mailboxFolder` in node.json). `gather_mail` moves there the node's saved emails whose message
//! is elsewhere: an exception to "the tool never changes the mailbox" the user asked for upstream (P-085).
//! `collect_mail` is the other way round: the messages in that folder that the node does not hold are saved into
//! it; it only reads the mailbox. `make_mailbox_folder`, `move_mailbox_folder` and `rename_mailbox_folder` are a
//! further exception (P-196, P-197). No folder is deleted here, and no message is deleted or marked.
//!
//! Upstream asks the mailbox for four messages at a time; here they are asked one after the other. What is
//! asked, and what is answered, is the same.

use crate::emails::{AddOptions, EmailEntry, Mailer, add_email, email_key, read_emails, save_email, shift_day, text_of};
use crate::errors::{Error, Result};
use crate::store::{Cx, Tree, TreeNode, save_node};
use crate::text::{compare, js_re, js_trim, nfc, utf16_len, utf16_slice};
use serde_json::{Value, json};
use unicode_normalization::UnicodeNormalization;

/// A folder as the mail command lists it.
#[derive(Clone)]
struct MailFolder {
    id: String,
    name: String,
    path: String,
    total: Option<Value>,
    unread: Option<Value>,
    /// The mailbox's own name for a folder it keeps for a purpose ("inbox", "deleteditems").
    well_known: Option<String>,
    /// The folder it is in, when the mail command says so.
    parent: Option<String>,
    /// The folders in it, when the mail command nests them (it also lists them flat, each with its parent).
    children: Vec<MailFolder>,
}

fn folder_of(value: &Value) -> MailFolder {
    let text = |key: &str| text_of(value, key).map(str::to_string);
    MailFolder {
        id: text("id").unwrap_or_default(),
        name: text("name").unwrap_or_default(),
        path: text("path").unwrap_or_default(),
        total: value.get("total").filter(|v| !v.is_null()).cloned(),
        unread: value.get("unread").filter(|v| !v.is_null()).cloned(),
        well_known: text("wellKnownName").filter(|name| !name.is_empty()),
        parent: text("parentId"),
        children: value.get("childFolders").and_then(Value::as_array).map(|all| all.iter().map(folder_of).collect()).unwrap_or_default(),
    }
}

fn args(parts: &[&str]) -> Vec<String> {
    parts.iter().map(|p| p.to_string()).collect()
}

/// Every folder of the mailbox, flat.
fn all_folders(mail: &Mailer) -> Result<Vec<MailFolder>> {
    let top = mail.json(&args(&["folders", "list"]))?;
    fn walk(folders: &[MailFolder], all: &mut Vec<MailFolder>) {
        for f in folders {
            all.push(f.clone());
            walk(&f.children, all);
        }
    }
    let mut all = Vec::new();
    walk(&top.as_array().map(|list| list.iter().map(folder_of).collect::<Vec<_>>()).unwrap_or_default(), &mut all);
    Ok(all)
}

/// Adds the folders that are in one of `ids`, however deep, by the folder each says it is in.
fn grow(all: &[MailFolder], ids: &mut Vec<String>, top: Option<&str>) {
    let mut grew = true;
    while grew {
        grew = false;
        for f in all {
            let inside = f.parent.as_ref().is_some_and(|parent| Some(parent.as_str()) == top || ids.contains(parent));
            if inside && !ids.contains(&f.id) {
                ids.push(f.id.clone());
                grew = true;
            }
        }
    }
}

fn take_nested(f: &MailFolder, ids: &mut Vec<String>) {
    for child in &f.children {
        ids.push(child.id.clone());
        take_nested(child, ids);
    }
}

/// The ids of the mailbox's Deleted Items and of every folder under it: what is there the user has thrown away.
fn deleted_folders(all: &[MailFolder]) -> Vec<String> {
    let mut ids = Vec::new();
    for f in all.iter().filter(|f| f.well_known.as_ref().is_some_and(|name| name.to_lowercase() == "deleteditems")) {
        ids.push(f.id.clone());
        take_nested(f, &mut ids);
    }
    grow(all, &mut ids, None);
    ids
}

/// The ids of the folders inside a folder, however deep.
fn folders_inside(all: &[MailFolder], id: &str) -> Vec<String> {
    let mut ids = Vec::new();
    if let Some(top) = all.iter().find(|f| f.id == id) {
        take_nested(top, &mut ids);
    }
    grow(all, &mut ids, Some(id));
    ids
}

fn fold(text: &str) -> String {
    let decomposed: String = text.nfd().collect();
    js_re!(r"\p{M}").replace_all(&decomposed, "").to_lowercase()
}

/// The mailbox's folders, in the mailbox's order, for choosing one: each with its path, name, depth and counts.
/// `matching`: only those whose path holds every word of it (case and accents do not matter).
pub fn list_mailbox_folders(mail: &Mailer, matching: Option<&str>) -> Result<Vec<Value>> {
    let folded = fold(matching.unwrap_or(""));
    let words: Vec<&str> = js_re!(r"{S}+").split(&folded).filter(|w| !w.is_empty()).collect();
    Ok(all_folders(mail)?
        .into_iter()
        .filter(|f| words.iter().all(|w| fold(&f.path).contains(w)))
        .map(|f| json!({ "path": f.path, "name": f.name, "depth": f.path.split('/').count() - 1, "total": f.total, "unread": f.unread }))
        .collect())
}

fn same(path: &str) -> String {
    nfc(path).to_lowercase()
}

fn clean_path(path: &str) -> String {
    nfc(path).split('/').map(js_trim).filter(|part| !part.is_empty()).collect::<Vec<_>>().join("/")
}

/// The folder with this path (case does not matter), or an error that names the near ones.
fn find_folder<'a>(all: &'a [MailFolder], path: &str) -> Result<&'a MailFolder> {
    let normal = nfc(path);
    let wanted = js_trim(&normal).trim_matches('/');
    if wanted.is_empty() {
        return Err(Error::usage("The mailbox folder is empty: give a path such as \"Inbox/Projects/Alpha\"."));
    }
    if let Some(found) = all.iter().find(|f| same(&f.path) == same(wanted)) {
        return Ok(found);
    }
    let last = wanted.rsplit('/').next().unwrap_or("").to_lowercase();
    let near: Vec<&str> = all.iter().filter(|f| f.name.to_lowercase().contains(&last)).map(|f| f.path.as_str()).take(8).collect();
    Err(Error::not_found(format!("No mailbox folder \"{wanted}\".{}", if near.is_empty() { String::new() } else { format!(" Near: {}.", near.join("; ")) })))
}

/// The path, as the mailbox writes it, of the folder the user named. Upstream's `findMailboxFolder`.
pub fn mailbox_folder_path(mail: &Mailer, path: &str) -> Result<String> {
    // The name is looked at before the mailbox is asked only when it is empty.
    let normal = nfc(path);
    if js_trim(&normal).trim_matches('/').is_empty() {
        return Err(Error::usage("The mailbox folder is empty: give a path such as \"Inbox/Projects/Alpha\"."));
    }
    Ok(find_folder(&all_folders(mail)?, path)?.path.clone())
}

const EMPTY: &str = "The mailbox folder is empty: give a path such as \"Inbox/Projects/Alpha\".";

/// Makes a folder in the mailbox, and the folders above it that are missing. A folder that is there is left as
/// it is. Never under Deleted Items.
pub fn make_mailbox_folder(mail: &Mailer, path: &str) -> Result<Value> {
    let cleaned = clean_path(path);
    let parts: Vec<&str> = cleaned.split('/').filter(|p| !p.is_empty()).collect();
    if parts.is_empty() {
        return Err(Error::usage(EMPTY));
    }
    let all = all_folders(mail)?;
    let deleted = deleted_folders(&all);
    let mut created: Vec<String> = Vec::new();
    // A first part that is not there, with more below it, is more likely a wrong name than a wish for a new
    // top-level folder: nothing is made, and the top-level folders are named.
    if parts.len() > 1 && !all.iter().any(|f| same(&f.path) == same(parts[0])) {
        let tops: Vec<&str> = all.iter().filter(|f| !f.path.contains('/')).map(|f| f.path.as_str()).take(30).collect();
        return Err(Error::not_found(format!(
            "No top-level mailbox folder \"{}\", so nothing was made under it. The top-level folders: {}. To make a new top-level folder, make it first by its name alone.",
            parts[0],
            tops.join("; ")
        )));
    }
    // (id, path) of the folder made or found last.
    let mut parent: Option<(String, String)> = None;
    for name in parts {
        let here = match &parent {
            None => name.to_string(),
            Some((_, above)) => format!("{above}/{name}"),
        };
        if let Some(found) = all.iter().find(|f| same(&f.path) == same(&here)) {
            if deleted.contains(&found.id) {
                return Err(Error::usage(format!("\"{}\" is in the mailbox's Deleted Items: no folder is made there.", found.path)));
            }
            parent = Some((found.id.clone(), found.path.clone()));
            continue;
        }
        let mut call = args(&["folders", "create", name]);
        if let Some((id, _)) = &parent {
            call.extend(["--parent".to_string(), id.clone()]);
        }
        let made = mail.json(&call)?;
        let Some(id) = text_of(&made, "id").filter(|id| !id.is_empty()) else {
            return Err(Error::new("mail", format!("The mail command did not say which folder it made for \"{here}\".")));
        };
        parent = Some((id.to_string(), here.clone()));
        created.push(here);
    }
    Ok(json!({ "folder": parent.map(|(_, path)| path), "created": created, "existed": created.is_empty() }))
}

/// The nodes whose mailbox folder is the folder or under it, each with what its `mailboxFolder` becomes.
fn followers(tree: &Tree, folder: &MailFolder, new_path: &str) -> Vec<(usize, Value)> {
    let mut out = Vec::new();
    for (ix, n) in tree.all.iter().enumerate() {
        let Some(at) = n.data.0.get("mailboxFolder").and_then(Value::as_str) else { continue };
        if same(at) == same(&folder.path) || same(at).starts_with(&format!("{}/", same(&folder.path))) {
            let cleaned = clean_path(at);
            let becomes = format!("{new_path}{}", utf16_slice(&cleaned, utf16_len(&clean_path(&folder.path)), usize::MAX));
            out.push((ix, json!({ "id": n.data.id(), "path": n.path, "mailboxFolder": at, "becomes": becomes })));
        }
    }
    out
}

fn follow(cx: &Cx, tree: &mut Tree, follows: &[(usize, Value)]) -> Result<()> {
    for (ix, row) in follows {
        let node = &mut tree.all[*ix];
        node.data.set("mailboxFolder", row["becomes"].clone());
        save_node(cx, node)?;
    }
    Ok(())
}

/// Moves a mailbox folder, with everything in it, under another folder or to the top level. Without `confirm`
/// it only says what would happen. Refused: a folder the mailbox keeps for a purpose, a destination inside the
/// folder itself, a destination in Deleted Items (that would be a deletion), and a name that is taken there.
/// The nodes whose mailbox folder is the moved one or under it follow.
pub fn move_mailbox_folder(cx: &Cx, mail: &Mailer, tree: &mut Tree, path: &str, to: Option<&str>, confirm: bool) -> Result<Value> {
    let all = all_folders(mail)?;
    let folder = find_folder(&all, path)?;
    if let Some(purpose) = &folder.well_known {
        return Err(Error::usage(format!("\"{}\" is a folder the mailbox keeps for a purpose ({purpose}): it is not moved.", folder.path)));
    }
    let deleted = deleted_folders(&all);
    if deleted.contains(&folder.id) {
        return Err(Error::usage(format!("\"{}\" is in the mailbox's Deleted Items: it is not moved from here.", folder.path)));
    }
    let within = folders_inside(&all, &folder.id);
    let destination = match to {
        Some(to) => Some(find_folder(&all, to)?),
        None => None,
    };
    if let Some(destination) = destination {
        if destination.id == folder.id || within.contains(&destination.id) {
            return Err(Error::usage(format!("\"{}\" cannot be moved into itself (\"{}\").", folder.path, destination.path)));
        }
        if deleted.contains(&destination.id) {
            return Err(Error::usage(format!("\"{}\" is in the mailbox's Deleted Items: moving a folder there would delete it, and this command does not delete.", destination.path)));
        }
    }
    let new_path = match destination {
        None => folder.name.clone(),
        Some(destination) => format!("{}/{}", destination.path, folder.name),
    };
    if same(&new_path) == same(&folder.path) {
        return Err(Error::usage(format!("\"{}\" is there already.", folder.path)));
    }
    if all.iter().any(|f| same(&f.path) == same(&new_path)) {
        return Err(Error::conflict(format!("There is a folder \"{new_path}\" already: a folder is not moved onto another.")));
    }
    let follows = followers(tree, folder, &new_path);
    let mut plan = json!({
        "folder": folder.path,
        "to": destination.map(|d| d.path.clone()),
        "newPath": new_path,
        "emails": folder.total,
        "foldersInside": all.iter().filter(|f| within.contains(&f.id)).map(|f| f.path.clone()).collect::<Vec<_>>(),
        "nodes": follows.iter().map(|(_, row)| row.clone()).collect::<Vec<_>>(),
    });
    if confirm {
        // "msgfolderroot" is the mail command's name for the top level.
        mail.json(&args(&["folders", "move", &folder.id, "--to", destination.map(|d| d.id.as_str()).unwrap_or("msgfolderroot")]))?;
        follow(cx, tree, &follows)?;
    }
    plan["moved"] = json!(confirm);
    Ok(plan)
}

/// Renames a mailbox folder. Without `confirm` it only says what would happen. Refused: a folder the mailbox
/// keeps for a purpose, a folder in Deleted Items, an empty name or one with a "/", and a name another folder
/// beside it has. The nodes whose mailbox folder is the renamed one or under it follow.
pub fn rename_mailbox_folder(cx: &Cx, mail: &Mailer, tree: &mut Tree, path: &str, name: &str, confirm: bool) -> Result<Value> {
    let normal = nfc(name);
    let wanted = js_trim(&normal);
    if wanted.is_empty() {
        return Err(Error::usage("The new name is empty."));
    }
    if wanted.contains('/') {
        return Err(Error::usage(format!("A mailbox folder's name cannot hold \"/\" here (folders are named by their path): \"{wanted}\".")));
    }
    let all = all_folders(mail)?;
    let folder = find_folder(&all, path)?;
    if let Some(purpose) = &folder.well_known {
        return Err(Error::usage(format!("\"{}\" is a folder the mailbox keeps for a purpose ({purpose}): it is not renamed.", folder.path)));
    }
    if deleted_folders(&all).contains(&folder.id) {
        return Err(Error::usage(format!("\"{}\" is in the mailbox's Deleted Items: it is not renamed.", folder.path)));
    }
    if wanted == folder.name {
        return Err(Error::usage(format!("\"{}\" has that name already.", folder.path)));
    }
    let cleaned = clean_path(&folder.path);
    let above = utf16_slice(&cleaned, 0, utf16_len(&cleaned).saturating_sub(utf16_len(&nfc(&folder.name))));
    let new_path = format!("{above}{wanted}");
    if all.iter().any(|f| f.id != folder.id && same(&f.path) == same(&new_path)) {
        return Err(Error::conflict(format!("There is a folder \"{new_path}\" already.")));
    }
    let within = folders_inside(&all, &folder.id);
    let follows = followers(tree, folder, &new_path);
    let mut plan = json!({
        "folder": folder.path,
        "name": wanted,
        "newPath": new_path,
        "foldersInside": all.iter().filter(|f| within.contains(&f.id)).map(|f| f.path.clone()).collect::<Vec<_>>(),
        "nodes": follows.iter().map(|(_, row)| row.clone()).collect::<Vec<_>>(),
    });
    if confirm {
        mail.json(&args(&["folders", "rename", &folder.id, wanted]))?;
        follow(cx, tree, &follows)?;
    }
    plan["renamed"] = json!(confirm);
    Ok(plan)
}

/* ---------- gathering a node's emails into its folder, and collecting what is in the folder ---------- */

/// Where a saved email's message is now.
struct Located {
    /// The email's place among the node's emails.
    e: usize,
    /// The message's id now, or none when it is not in the mailbox any more.
    id: Option<String>,
    folder: Option<String>,
}

/// What a long command is doing, for a caller that shows it: the step, and how far it is.
pub type Progress<'a> = &'a mut dyn FnMut(&str, usize, usize);

/// True when the mailbox said that no message has this id (it moved, or it is gone), not that the call failed.
fn unknown_id(error: &Error) -> bool {
    error.kind == "mail" && js_re!(r"(?i)ItemNotFound|IdMalformed|InvalidId|(?-u:\b)404(?-u:\b)|not[- ]found|No message").is_match(&error.message)
}

/// One message by its id; none when the mailbox has none with it. Another failure is tried again, then raised.
fn by_id(mail: &Mailer, id: &str) -> Result<Option<Value>> {
    let mut attempt: u32 = 1;
    loop {
        match mail.json(&args(&["messages", "get", id, "--format", "none"])) {
            Ok(message) => return Ok(Some(message)),
            Err(error) if unknown_id(&error) => return Ok(None),
            Err(error) if attempt == 4 => return Err(error),
            Err(_) => mail.port.pause(1000 * 2u64.pow(attempt - 1)),
        }
        attempt += 1;
    }
}

/// The messages of a folder (up to 5000, newest first): what is there is known from one listing.
fn folder_messages(mail: &Mailer, folder: &str) -> Result<Vec<Value>> {
    let page = mail.json(&args(&["messages", "list", "--folder", folder, "--top", "100", "--max", "5000"]))?;
    Ok(page.get("messages").and_then(Value::as_array).cloned().unwrap_or_default())
}

fn id_of(message: &Value) -> Option<String> {
    text_of(message, "id").map(str::to_string)
}

fn folder_id(message: &Value) -> Option<String> {
    text_of(message, "folderId").filter(|f| !f.is_empty()).map(str::to_string)
}

/// Finds every saved email's message. First the node's mailbox folder is listed once: an email whose id or key
/// is there needs no call of its own. The others are asked for by the id they had; those whose id the mailbox
/// does not know (Outlook changed it when the message moved) are looked for by their key among the sender's
/// messages around their date, one search for all the emails of the same sender and days.
fn locate_all(mail: &Mailer, entries: &[EmailEntry], folder: &str, folder_total: Option<f64>, progress: Progress) -> Result<Vec<Located>> {
    progress("folder", 0, 1);
    // A folder far larger than the node's emails (the Inbox itself) is not worth listing.
    let huge = folder_total.is_some_and(|total| total > 1000.0 && total > 10.0 * entries.len() as f64);
    let in_folder = if huge { Vec::new() } else { folder_messages(mail, folder)? };
    progress("folder", 1, 1);
    let mut located: Vec<Option<Located>> = (0..entries.len()).map(|_| None).collect();
    let mut asked = Vec::new();
    for (e, entry) in entries.iter().enumerate() {
        let (id, key) = (entry.email.get("messageId"), entry.email.get("key").and_then(Value::as_str));
        // The last message of the listing with that id, else with that key (as a map of them gives).
        let hit = in_folder.iter().rev().find(|m| m.get("id").is_some() && m.get("id") == id).or_else(|| in_folder.iter().rev().find(|m| Some(email_key(m).as_str()) == key));
        match hit {
            Some(hit) => located[e] = Some(Located { e, id: id_of(hit), folder: Some(folder.to_string()) }),
            None => asked.push(e),
        }
    }
    let mut done = entries.len() - asked.len();
    progress("find", done, entries.len());
    let mut lost = Vec::new();
    for e in asked {
        match by_id(mail, entries[e].email.get("messageId").and_then(Value::as_str).unwrap_or("undefined"))? {
            Some(m) => {
                located[e] = Some(Located { e, id: id_of(&m), folder: folder_id(&m) });
                done += 1;
                progress("find", done, entries.len());
            }
            None => lost.push(e),
        }
    }
    // The same sender and days are searched once, whoever asks.
    let mut searches: Vec<(Vec<String>, Vec<Value>)> = Vec::new();
    if !lost.is_empty() {
        progress("search", 0, lost.len());
    }
    for (searched, e) in lost.iter().enumerate() {
        let email = &entries[*e].email;
        let when = email.get("received").and_then(Value::as_str).filter(|w| !w.is_empty()).or(email.get("sent").and_then(Value::as_str).filter(|w| !w.is_empty()));
        let mut found = Located { e: *e, id: None, folder: None };
        if let Some(when) = when {
            let mut call = args(&["messages", "search", "--after", &shift_day(when, -1)?, "--before", &shift_day(when, 2)?, "--top", "250", "--max", "1000"]);
            if let Some(address) = email.get("from").and_then(|f| text_of(f, "address")).filter(|a| !a.is_empty()) {
                call.extend(["--from".to_string(), address.to_string()]);
            }
            let hits = match searches.iter().find(|(known, _)| *known == call) {
                Some((_, hits)) => hits.clone(),
                None => {
                    let page = mail.json(&call)?;
                    let hits = page.get("messages").and_then(Value::as_array).cloned().unwrap_or_default();
                    searches.push((call, hits.clone()));
                    hits
                }
            };
            if let Some(hit) = hits.iter().find(|m| Some(email_key(m).as_str()) == email.get("key").and_then(Value::as_str)) {
                if folder_id(hit).is_some() {
                    found = Located { e: *e, id: id_of(hit), folder: folder_id(hit) };
                } else if let Some(m) = by_id(mail, text_of(hit, "id").unwrap_or("undefined"))? {
                    found = Located { e: *e, id: id_of(&m), folder: folder_id(&m) };
                }
            }
        }
        located[*e] = Some(found);
        progress("search", searched + 1, lost.len());
    }
    Ok(located.into_iter().map(|l| l.expect("every email was looked for")).collect())
}

fn row(entries: &[EmailEntry], l: &Located, paths: &[(String, String)]) -> Value {
    let e = &entries[l.e].email;
    let mut out = serde_json::Map::new();
    for key in ["key", "subject"] {
        if let Some(value) = e.get(key) {
            out.insert(key.into(), value.clone());
        }
    }
    out.insert("from".into(), e.get("from").cloned().unwrap_or(Value::Null));
    if let Some(sent) = e.get("sent") {
        out.insert("sent".into(), sent.clone());
    }
    // The mailbox folder the message is in now; null when it is not in the mailbox or the folder is unknown.
    let current = l.folder.as_ref().and_then(|id| paths.iter().rev().find(|(known, _)| known == id)).map(|(_, path)| path.clone());
    out.insert("currentFolder".into(), json!(current));
    Value::Object(out)
}

fn keep_id(entries: &mut [EmailEntry], e: usize, id: &str) -> Result<()> {
    if entries[e].email.get("messageId").and_then(Value::as_str) == Some(id) {
        return Ok(());
    }
    entries[e].email.insert("messageId".into(), json!(id));
    save_email(&entries[e])
}

fn own_folder(node: &TreeNode) -> Result<&str> {
    match node.data.0.get("mailboxFolder").and_then(Value::as_str).filter(|path| !path.is_empty()) {
        Some(path) => Ok(path),
        None => Err(Error::usage(format!("\"{}\" has no mailbox folder: set one with email inbox {} --set <folder>.", node.path, node.path))),
    }
}

fn total_of(folder: &MailFolder) -> Option<f64> {
    folder.total.as_ref().and_then(Value::as_f64)
}

/// The node's saved emails whose message is not in its mailbox folder; with `confirm`, moves them there (the mail
/// command's `messages move`, one step of its undo history) and keeps their new ids.
pub fn gather_mail(mail: &Mailer, node: &TreeNode, confirm: bool, progress: Progress, only: Option<&[String]>) -> Result<Value> {
    let path = own_folder(node)?;
    let all = all_folders(mail)?;
    let paths: Vec<(String, String)> = all.iter().map(|f| (f.id.clone(), f.path.clone())).collect();
    let folder = find_folder(&all, path)?;
    let mut entries = read_emails(node)?;
    let mut located = locate_all(mail, &entries, &folder.id, total_of(folder), progress)?;
    // Newest first, by when the email was sent (else received).
    let when = |l: &Located| -> String {
        let e = &entries[l.e].email;
        e.get("sent").and_then(Value::as_str).or(e.get("received").and_then(Value::as_str)).unwrap_or("").to_string()
    };
    located.sort_by(|a, b| compare(&when(b), &when(a)));
    let is_there = |l: &Located| l.id.is_some() && l.folder.as_deref() == Some(folder.id.as_str());
    // What the user deleted in the mailbox is left where it is: it is listed apart and never moved.
    let binned = deleted_folders(&all);
    let is_thrown = |l: &Located| l.id.is_some() && l.folder.as_ref().is_some_and(|f| *f != folder.id && binned.contains(f));
    let is_movable = |l: &Located| l.id.is_some() && l.folder.as_deref() != Some(folder.id.as_str()) && !is_thrown(l);
    let key_of = |l: &Located| entries[l.e].email.get("key").and_then(Value::as_str).unwrap_or("").to_string();
    // With `only`, the emails the user chose among them, by key; each must be one that could move.
    if let Some(only) = only {
        let unknown: Vec<String> = only.iter().filter(|key| !located.iter().any(|l| is_movable(l) && key_of(l) == **key)).map(|key| format!("\"{key}\"")).collect();
        if !unknown.is_empty() {
            return Err(Error::usage(format!(
                "email gather: {} {} not among the emails that can move into \"{}\" (see the list without --only).",
                unknown.join(", "),
                if unknown.len() == 1 { "is" } else { "are" },
                folder.path
            )));
        }
    }
    let elsewhere: Vec<usize> = (0..located.len()).filter(|i| is_movable(&located[*i]) && only.is_none_or(|only| only.contains(&key_of(&located[*i])))).collect();
    let rows = |pick: &dyn Fn(&Located) -> bool| located.iter().filter(|l| pick(l)).map(|l| row(&entries, l, &paths)).collect::<Vec<_>>();
    let mut result = json!({
        "node": node.path,
        "folder": folder.path,
        "toMove": rows(&is_movable),
        "alreadyThere": located.iter().filter(|l| is_there(l)).count(),
        // In the mailbox's Deleted Items: not proposed, not moved.
        "deleted": rows(&is_thrown),
        "notInMailbox": rows(&|l| l.id.is_none()),
        "moved": [],
        "failed": [],
    });
    // The id each message has now is kept, so the next time finds it at once.
    let kept: Vec<(usize, String)> = [&is_there as &dyn Fn(&Located) -> bool, &is_movable, &is_thrown]
        .iter()
        .flat_map(|pick| located.iter().filter(|l| pick(l)).map(|l| (l.e, l.id.clone().expect("it has an id"))).collect::<Vec<_>>())
        .collect();
    let moving: Vec<(usize, String, Value)> = elsewhere.iter().map(|i| (located[*i].e, located[*i].id.clone().expect("it has an id"), row(&entries, &located[*i], &paths))).collect();
    for (e, id) in &kept {
        keep_id(&mut entries, *e, id)?;
    }
    if !confirm || moving.is_empty() {
        return Ok(result);
    }
    progress("move", 0, moving.len());
    let mut call = args(&["messages", "move"]);
    call.extend(moving.iter().map(|(_, id, _)| id.clone()));
    call.extend(["--to".to_string(), folder.id.clone()]);
    let answer = mail.json(&call)?;
    let failed = answer.get("failed").and_then(Value::as_array).cloned().unwrap_or_default();
    let (mut moved, mut not_moved) = (Vec::new(), Vec::new());
    for (e, id, mut shown) in moving {
        if let Some(failure) = failed.iter().rev().find(|f| text_of(f, "id") == Some(id.as_str())) {
            if let Some(error) = failure.get("error") {
                shown["error"] = error.clone();
            }
            not_moved.push(shown);
            continue;
        }
        let new_id = answer.get("newIds").and_then(|ids| ids.get(&id)).and_then(Value::as_str).unwrap_or(&id).to_string();
        keep_id(&mut entries, e, &new_id)?;
        shown["currentFolder"] = json!(folder.path);
        moved.push(shown);
    }
    progress("move", moved.len(), elsewhere.len());
    result["moved"] = Value::Array(moved);
    result["failed"] = Value::Array(not_moved);
    Ok(result)
}

/// The messages in the node's mailbox folder that are not saved in the node (nor in `held`, the emails of the
/// node and of the nodes under it): the user filed them there in the mailbox. With `confirm` they are saved
/// into the node like `email add` does, with their attachments unless `attachments` is false. One that cannot be
/// saved does not stop the others. The mailbox is only read.
pub fn collect_mail(cx: &Cx, mail: &Mailer, node: &TreeNode, held: &[EmailEntry], confirm: bool, attachments: bool, progress: Progress) -> Result<Value> {
    let path = own_folder(node)?;
    let all = all_folders(mail)?;
    let folder = find_folder(&all, path)?;
    progress("folder", 0, 1);
    let listed = folder_messages(mail, &folder.id)?;
    progress("folder", 1, 1);
    let is_held = |m: &Value| held.iter().any(|e| (m.get("id").is_some() && e.email.get("messageId") == m.get("id")) || e.email.get("key").and_then(Value::as_str) == Some(email_key(m).as_str()));
    let mut fresh: Vec<&Value> = listed.iter().filter(|m| !is_held(m)).collect();
    fresh.sort_by(|a, b| compare(text_of(b, "sent").unwrap_or(""), text_of(a, "sent").unwrap_or("")));
    let shown = |m: &Value| {
        let subject = text_of(m, "subject").map(js_trim).filter(|s| !s.is_empty()).unwrap_or("(no subject)");
        let mut out = serde_json::Map::new();
        if let Some(id) = m.get("id") {
            out.insert("id".into(), id.clone());
        }
        out.insert("key".into(), json!(email_key(m)));
        out.insert("subject".into(), json!(subject));
        out.insert("from".into(), m.get("from").cloned().unwrap_or(Value::Null));
        out.insert("sent".into(), m.get("sent").cloned().unwrap_or(Value::Null));
        out.insert("hasAttachments".into(), json!(m.get("hasAttachments") == Some(&Value::Bool(true))));
        out.insert("meetingRequest".into(), json!(m.get("meetingRequest") == Some(&Value::Bool(true))));
        Value::Object(out)
    };
    let (mut saved, mut failed) = (Vec::new(), Vec::new());
    if confirm && !fresh.is_empty() {
        progress("save", 0, fresh.len());
        for (n, m) in fresh.iter().enumerate() {
            let options = AddOptions { thread: false, attachments, only: &[], note: None };
            match add_email(cx, mail, node, text_of(m, "id").unwrap_or("undefined"), &options) {
                Ok(_) => saved.push(shown(m)),
                Err(error) => {
                    let mut row = shown(m);
                    row["error"] = json!(error.message);
                    failed.push(row);
                }
            }
            progress("save", n + 1, fresh.len());
        }
    }
    Ok(json!({
        "node": node.path,
        "folder": folder.path,
        "inFolder": listed.len(),
        "alreadySaved": listed.len() - fresh.len(),
        // The folder holds more messages than one listing gives: the older ones were not looked at.
        "partial": total_of(folder).is_some_and(|total| total > listed.len() as f64),
        "toSave": fresh.iter().map(|m| shown(m)).collect::<Vec<_>>(),
        "saved": saved,
        "failed": failed,
    }))
}
