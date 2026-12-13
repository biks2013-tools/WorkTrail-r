//! Port of src/annotations.ts — the user's own note on one thing a node holds: a file or folder of its folder, a
//! document, a saved email, an attachment. Each is named by its path from the node's folder. A note on an email
//! is the `note` of its email.json; every other note is kept in the node's `node.json` under `itemNotes`.

use crate::emails::EMAIL_FILE;
use crate::errors::{Error, Result};
use crate::json::{js_order, read_object, write_json};
use crate::paths::{SEP, exists, is_absolute, join, join_tidy, relative};
use crate::store::{Cx, EMAILS_DIR, MARKER, NODE_FILE, NOTES_FILE, RELEASED_FILE, TreeNode, save_node};
use crate::text::{js_trim, nfc};
use serde_json::Value;
use worktrail_contract::Object;

/// The path from the node's folder for `path`, which is that or an absolute path inside the folder.
pub fn item_key(node: &TreeNode, path: &str) -> Result<String> {
    let absolute = if is_absolute(path) { path.to_string() } else { join_tidy(&node.dir, path) };
    let key = nfc(&relative(&node.dir, &absolute).split(SEP).filter(|part| !part.is_empty()).collect::<Vec<_>>().join("/"));
    if key.is_empty() || key.starts_with("..") {
        return Err(Error::usage(format!("\"{path}\" is not inside \"{}\".", node.path)));
    }
    Ok(key)
}

fn email_file_of(node: &TreeNode, key: &str) -> Option<String> {
    let parts: Vec<&str> = key.split('/').collect();
    if parts.len() != 2 || parts[0] != EMAILS_DIR {
        return None;
    }
    Some(join(&join_tidy(&node.dir, key), EMAIL_FILE)).filter(|file| exists(file))
}

/// The note on the thing at `file` (absolute), or nothing. Emails carry theirs in email.json and are not asked here.
pub fn note_of(node: &TreeNode, file: &str) -> Option<String> {
    let notes = node.data.0.get("itemNotes")?.as_object()?;
    let key = nfc(&relative(&node.dir, file).split(SEP).collect::<Vec<_>>().join("/"));
    notes.get(&key).and_then(Value::as_str).map(str::to_string)
}

/// Puts a note on a thing of the node, or with an empty text takes it away. Notes of things that are gone are
/// dropped. Answers the thing's path and the note it has now.
pub fn annotate(cx: &Cx, node: &mut TreeNode, path: &str, text: &str) -> Result<(String, Option<String>)> {
    let key = item_key(node, path)?;
    if !exists(&join_tidy(&node.dir, &key)) {
        return Err(Error::not_found(format!("\"{}\" has nothing at \"{key}\".", node.path)));
    }
    if [NODE_FILE, NOTES_FILE, RELEASED_FILE, MARKER].contains(&key.as_str()) {
        return Err(Error::usage(format!("\"{key}\" is the tree's own file. Notes about the node itself go to its notes (note add).")));
    }
    let note = js_trim(text);
    let answer = (key.clone(), if note.is_empty() { None } else { Some(note.to_string()) });
    if let Some(email_file) = email_file_of(node, &key) {
        let mut email = read_object(&email_file)?;
        if note.is_empty() {
            email.shift_remove("note");
        } else {
            email.insert("note".to_string(), Value::from(note));
        }
        write_json(&email_file, &email)?;
        return Ok(answer);
    }
    let mut notes = Object::new();
    if let Some(Value::Object(known)) = node.data.0.get("itemNotes") {
        for (path, value) in known {
            if exists(&join_tidy(&node.dir, path)) {
                notes.insert(path.clone(), value.clone());
            }
        }
    }
    if note.is_empty() {
        notes.shift_remove(&key);
    } else {
        notes.insert(key, Value::from(note));
    }
    if notes.is_empty() { node.data.delete("itemNotes") } else { node.data.set("itemNotes", Value::Object(js_order(notes))) }
    save_node(cx, node)?;
    Ok(answer)
}
