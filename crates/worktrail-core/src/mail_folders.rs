//! Port of src/mailFolders.ts — the user's folders for a node's saved emails and attachments: names only, one
//! level, one set for both. The list is in node.json (`mailFolders`); an email's folder is in its email.json
//! (`mailFolder`); an attachment follows its email's folder unless it has one of its own (`mailFolder` on the
//! attachment: a name, or null for "no folder" whatever its email's is). Nothing is moved on disk.

use crate::emails::{EmailEntry, attachment_folder, attachments_mut, attachments_of, read_emails, same_path, save_email, saved_file, text_of};
use crate::errors::{Error, Result};
use crate::paths::{is_absolute, join_tidy, relative};
use crate::store::{Cx, TreeNode, save_node};
use crate::text::{js_trim, norm, utf16_len};
use serde_json::{Value, json};

const MAX_NAME: usize = 80;

pub fn mail_folders(node: &TreeNode) -> Vec<String> {
    node.data.strings("mailFolders")
}

fn check_name(name: &str) -> Result<String> {
    let clean = js_trim(name);
    if clean.is_empty() {
        return Err(Error::usage("A folder needs a name."));
    }
    if utf16_len(clean) > MAX_NAME {
        return Err(Error::usage(format!("A folder's name can have up to {MAX_NAME} characters.")));
    }
    if clean.contains('/') {
        return Err(Error::usage("Folders are one level: a name cannot contain \"/\"."));
    }
    Ok(clean.to_string())
}

/// The folder of the list that has this name (case and accents as typed, compared without case).
fn find_folder(node: &TreeNode, name: &str) -> Result<String> {
    let known = mail_folders(node);
    match known.iter().find(|f| norm(f) == norm(js_trim(name))) {
        Some(found) => Ok(found.clone()),
        None => Err(Error::not_found(format!("\"{}\" has no folder \"{name}\".{}", node.path, if known.is_empty() { String::new() } else { format!(" It has: {}.", known.join(", ")) }))),
    }
}

fn in_folder(value: Option<&Value>, name: &str) -> bool {
    value.and_then(Value::as_str) == Some(name)
}

pub fn list_mail_folders(node: &TreeNode) -> Result<Vec<Value>> {
    let emails = read_emails(node)?;
    Ok(mail_folders(node)
        .into_iter()
        .map(|name| {
            let held = emails.iter().filter(|e| in_folder(e.email.get("mailFolder"), &name)).count();
            let attachments: usize = emails.iter().map(|e| attachments_of(&e.email).iter().filter(|a| saved_file(a).is_some() && in_folder(Some(&attachment_folder(&e.email, a)), &name)).count()).sum();
            json!({ "name": name, "emails": held, "attachments": attachments })
        })
        .collect())
}

pub fn add_mail_folder(cx: &Cx, node: &mut TreeNode, name: &str) -> Result<Value> {
    let clean = check_name(name)?;
    let mut folders = mail_folders(node);
    if folders.iter().any(|f| norm(f) == norm(&clean)) {
        return Err(Error::conflict(format!("\"{}\" already has a folder \"{clean}\".", node.path)));
    }
    folders.push(clean);
    node.data.set("mailFolders", json!(folders));
    save_node(cx, node)?;
    Ok(json!({ "node": node.path, "folders": folders }))
}

/// Renames the folder in the list and in every email and attachment filed in it.
pub fn rename_mail_folder(cx: &Cx, node: &mut TreeNode, name: &str, to: &str) -> Result<Value> {
    let old = find_folder(node, name)?;
    let clean = check_name(to)?;
    if mail_folders(node).iter().any(|f| *f != old && norm(f) == norm(&clean)) {
        return Err(Error::conflict(format!("\"{}\" already has a folder \"{clean}\".", node.path)));
    }
    let mut changed = 0;
    for mut entry in read_emails(node)? {
        let mut touched = false;
        if in_folder(entry.email.get("mailFolder"), &old) {
            entry.email.insert("mailFolder".into(), json!(clean));
            touched = true;
        }
        for a in attachments_mut(&mut entry.email) {
            if in_folder(a.get("mailFolder"), &old) {
                a["mailFolder"] = json!(clean);
                touched = true;
            }
        }
        if touched {
            save_email(&entry)?;
            changed += 1;
        }
    }
    let folders: Vec<String> = mail_folders(node).into_iter().map(|f| if f == old { clean.clone() } else { f }).collect();
    node.data.set("mailFolders", json!(folders));
    save_node(cx, node)?;
    Ok(json!({ "node": node.path, "renamed": old, "to": clean, "emailsChanged": changed }))
}

/// Takes the folder off the list; what was filed in it goes back to no folder. Nothing else changes.
pub fn remove_mail_folder(cx: &Cx, node: &mut TreeNode, name: &str) -> Result<Value> {
    let old = find_folder(node, name)?;
    let mut emails = 0;
    for mut entry in read_emails(node)? {
        let mut touched = false;
        if in_folder(entry.email.get("mailFolder"), &old) {
            entry.email.shift_remove("mailFolder");
            emails += 1;
            touched = true;
        }
        for a in attachments_mut(&mut entry.email) {
            // An attachment that had a folder of its own goes back to following its email.
            if in_folder(a.get("mailFolder"), &old) {
                if let Some(a) = a.as_object_mut() {
                    a.shift_remove("mailFolder");
                }
                touched = true;
            }
        }
        if touched {
            save_email(&entry)?;
        }
    }
    let left: Vec<String> = mail_folders(node).into_iter().filter(|f| *f != old).collect();
    if left.is_empty() {
        node.data.delete("mailFolders");
    } else {
        node.data.set("mailFolders", json!(left));
    }
    save_node(cx, node)?;
    Ok(json!({ "node": node.path, "removed": old, "emailsOut": emails }))
}

/// Files emails in a folder, or out of any (`to` none). Their attachments follow unless they have their own.
pub fn move_emails(node: &TreeNode, entries: &mut [EmailEntry], to: Option<&str>) -> Result<Value> {
    let folder = match to {
        Some(to) => Some(find_folder(node, to)?),
        None => None,
    };
    for entry in entries.iter_mut() {
        match &folder {
            None => {
                entry.email.shift_remove("mailFolder");
            }
            Some(folder) => {
                entry.email.insert("mailFolder".into(), json!(folder));
            }
        }
        save_email(entry)?;
    }
    Ok(json!({ "node": node.path, "folder": folder, "emails": entries.iter().map(|e| e.email.get("key").cloned().unwrap_or(Value::Null)).collect::<Vec<_>>() }))
}

/// The saved attachments named by their paths (absolute, or from the node's folder): for each, its email's
/// place in `emails` and its own place among that email's attachments. A path given twice is found twice.
pub fn find_attachments(node: &TreeNode, emails: &[EmailEntry], files: &[String]) -> Result<Vec<(usize, usize)>> {
    let mut found = Vec::new();
    for file in files {
        let path = if is_absolute(file) { file.clone() } else { join_tidy(&node.dir, file) };
        let hit = emails.iter().enumerate().find_map(|(e, entry)| {
            let a = attachments_of(&entry.email).iter().position(|a| saved_file(a).is_some_and(|file| same_path(&join_tidy(&entry.dir, file), &path)))?;
            Some((e, a))
        });
        match hit {
            Some(hit) => found.push(hit),
            None => return Err(Error::not_found(format!("\"{}\" has no saved attachment \"{}\".", node.path, relative(&node.dir, &path)))),
        }
    }
    Ok(found)
}

/// Writes the emails that hold the found attachments, each once, in the order they were first found.
pub fn save_touched(emails: &[EmailEntry], found: &[(usize, usize)]) -> Result<()> {
    let mut done: Vec<usize> = Vec::new();
    for (e, _) in found {
        if !done.contains(e) {
            done.push(*e);
            save_email(&emails[*e])?;
        }
    }
    Ok(())
}

/// Files attachments, given by their path: in a folder, in none (`to` none), or back with their email.
pub fn move_attachments(node: &TreeNode, files: &[String], to: Option<&str>, with_email: bool) -> Result<Value> {
    let folder = match to {
        Some(to) if !with_email => Some(find_folder(node, to)?),
        _ => None,
    };
    let mut emails = read_emails(node)?;
    let found = find_attachments(node, &emails, files)?;
    for (e, a) in &found {
        if let Some(attachment) = attachments_mut(&mut emails[*e].email)[*a].as_object_mut() {
            if with_email {
                attachment.shift_remove("mailFolder");
            } else {
                attachment.insert("mailFolder".into(), json!(folder));
            }
        }
    }
    save_touched(&emails, &found)?;
    Ok(json!({ "node": node.path, "folder": if with_email { json!("with its email") } else { json!(folder) }, "attachments": found.len() }))
}

/// Marks saved attachments of the node as its documents, or takes the mark away. The files stay where they
/// are, with their email; the mark is kept on the attachment in its email.json.
pub fn mark_attachments(node: &TreeNode, files: &[String], document: bool) -> Result<Value> {
    let mut emails = read_emails(node)?;
    let found = find_attachments(node, &emails, files)?;
    for (e, a) in &found {
        if let Some(attachment) = attachments_mut(&mut emails[*e].email)[*a].as_object_mut() {
            if document {
                attachment.insert("document".into(), json!(true));
            } else {
                attachment.shift_remove("document");
            }
        }
    }
    save_touched(&emails, &found)?;
    let names: Vec<Value> = found.iter().map(|(e, a)| text_of(&attachments_of(&emails[*e].email)[*a], "name").map(|n| json!(n)).unwrap_or(Value::Null)).collect();
    Ok(json!({ "node": node.path, "as": if document { "document" } else { "none" }, "attachments": names }))
}
