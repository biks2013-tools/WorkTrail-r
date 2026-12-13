//! Port of src/trash.ts — what was removed: listing it, putting it back, and the one place where anything is
//! erased for good (`trash delete`, `trash empty`: only with the user's yes, only direct children of a `.trash`).

use crate::brand::EXECUTABLE;
use crate::emails::attachment_restored;
use crate::errors::{Error, Result};
use crate::json::{read_object, write_json};
use crate::paths::{basename, dirname, exists, is_dir, join};
use crate::store::{TRASH_DIR, TRASH_INDEX, Tree};
use crate::text::compare;
use serde_json::Value;
use std::path::Path;
use worktrail_contract::{ErasedItem, Object, TrashErased, TrashRestored, Trashed};

fn read_index(trash: &str) -> Result<Object> {
    let file = join(trash, TRASH_INDEX);
    if exists(&file) { read_object(&file) } else { Ok(Object::new()) }
}

fn measure(path: &str) -> Result<(u64, u64)> {
    let stat = std::fs::symlink_metadata(path)?;
    if !stat.is_dir() {
        return Ok((1, stat.len()));
    }
    let (mut files, mut bytes) = (0, 0);
    for entry in std::fs::read_dir(path)? {
        let inner = measure(&entry?.path().to_string_lossy())?;
        files += inner.0;
        bytes += inner.1;
    }
    Ok((files, bytes))
}

/// The folders that have a trash: the root, the top-level folders outside it, and the meetings folder when it is set.
pub fn trash_homes(tree: &Tree, meetings_dir: Option<String>) -> Vec<String> {
    let mut homes: Vec<String> = Vec::new();
    for home in std::iter::once(tree.root.clone()).chain(tree.mounts.iter().map(|m| m.dir.clone())).chain(meetings_dir) {
        if !homes.contains(&home) {
            homes.push(home);
        }
    }
    homes
}

/// `2026-12-12T10-00-00-000Z-<name>`: the time as it is written in JSON, and the name.
fn stamp(id: &str) -> Option<(String, &str)> {
    let shape = "dddd-dd-ddTdd-dd-dd-dddZ-";
    let bytes = id.as_bytes();
    if bytes.len() < shape.len() || !shape.bytes().zip(bytes).all(|(s, b)| if s == b'd' { b.is_ascii_digit() } else { s == *b }) {
        return None;
    }
    Some((format!("{}T{}:{}:{}.{}Z", &id[0..10], &id[11..13], &id[14..16], &id[17..19], &id[20..23]), &id[shape.len()..]))
}

pub fn list_trash(homes: &[String]) -> Result<Vec<Trashed>> {
    let mut out = Vec::new();
    for home in homes {
        let trash = join(home, TRASH_DIR);
        if !exists(&trash) {
            continue;
        }
        let index = read_index(&trash)?;
        for entry in std::fs::read_dir(&trash)? {
            let id = entry?.file_name().to_string_lossy().into_owned();
            if id.starts_with('.') {
                continue;
            }
            let path = join(&trash, &id);
            let stamp = stamp(&id);
            let known = index.get(&id);
            let text = |key: &str| known.and_then(|k| k.get(key)).and_then(Value::as_str).map(str::to_string);
            let (files, bytes) = measure(&path)?;
            out.push(Trashed {
                name: match (known, &stamp) {
                    (Some(_), _) => basename(&text("from").unwrap_or_default()).to_string(),
                    (None, Some((_, name))) => name.to_string(),
                    (None, None) => id.clone(),
                },
                removed: text("removed").or(stamp.map(|(time, _)| time)),
                from: text("from"),
                folder: std::fs::metadata(&path)?.is_dir(),
                id,
                path,
                files,
                bytes,
                home: home.clone(),
            });
        }
    }
    out.sort_by(|a, b| compare(b.removed.as_deref().unwrap_or(""), a.removed.as_deref().unwrap_or("")));
    Ok(out)
}

/// The items named by their id or their path in a trash. Nothing outside a trash can be named.
fn find(homes: &[String], names: &[String]) -> Result<Vec<Trashed>> {
    let all = list_trash(homes)?;
    let mut wanted: Vec<&String> = Vec::new();
    for name in names {
        if !wanted.contains(&name) {
            wanted.push(name);
        }
    }
    wanted
        .into_iter()
        .map(|name| {
            let mut hits: Vec<&Trashed> = all.iter().filter(|item| if Path::new(name).is_absolute() { item.path == *name } else { item.id == *name }).collect();
            match hits.len() {
                0 => Err(Error::not_found(format!("Nothing in the trash is called \"{name}\". What is there: {EXECUTABLE} trash list"))),
                1 => Ok(hits.remove(0).clone()),
                _ => Err(Error::conflict(format!(
                    "\"{name}\" is in more than one trash; name it by its path: {}",
                    hits.iter().map(|h| h.path.as_str()).collect::<Vec<_>>().join(", ")
                ))),
            }
        })
        .collect()
}

fn forget(items: &[Trashed]) -> Result<()> {
    for item in items {
        let trash = dirname(&item.path);
        let mut index = read_index(&trash)?;
        if index.shift_remove(&item.id).is_some() {
            write_json(&join(&trash, TRASH_INDEX), &index)?;
        }
    }
    Ok(())
}

/// Puts a removed thing back where it was, or into the folder `to`. Nothing is put on top of something that is there.
pub fn restore_trash(homes: &[String], name: &str, to: Option<&str>) -> Result<TrashRestored> {
    let item = find(homes, &[name.to_string()])?.remove(0);
    if let Some(to) = to.filter(|to| !Path::new(to).is_absolute()) {
        return Err(Error::usage(format!("--to must be an absolute path of a folder, got \"{to}\".")));
    }
    let target = match (to, &item.from) {
        (Some(to), _) => join(to, &item.name),
        (None, Some(from)) => from.clone(),
        (None, None) => {
            return Err(Error::usage(format!(
                "Where \"{}\" was is not recorded (it was removed before the tool kept that). Say where it goes: --to <folder>",
                item.name
            )));
        }
    };
    let parent = dirname(&target);
    if !exists(&parent) {
        return Err(Error::not_found(format!("The folder it goes back into is no longer there: {parent}. Put it somewhere else with --to <folder>.")));
    }
    if exists(&target) {
        return Err(Error::conflict(format!("There is something at {target} already. Put it somewhere else with --to <folder>.")));
    }
    if let Err(error) = std::fs::rename(&item.path, &target) {
        if error.kind() == std::io::ErrorKind::CrossesDevices {
            return Err(Error::conflict(format!(
                "{target} is on another disk than the trash that holds \"{}\". Give a folder on the same disk with --to.",
                item.name
            )));
        }
        return Err(error.into());
    }
    forget(std::slice::from_ref(&item))?;
    // A removed attachment that goes back to its email is one of its attachments again.
    let attachment = attachment_restored(&target)?;
    Ok(TrashRestored { restored: item.name, to: target, folder: item.folder, attachment: attachment.then_some(true) })
}

fn erase(items: Vec<Trashed>, confirmed: bool) -> Result<TrashErased> {
    let (count, files, bytes) = (items.len() as u64, items.iter().map(|i| i.files).sum::<u64>(), items.iter().map(|i| i.bytes).sum::<u64>());
    if !items.is_empty() && !confirmed {
        let mut names = items.iter().take(10).map(|i| format!("\"{}\"", i.name)).collect::<Vec<_>>().join(", ");
        if items.len() > 10 {
            names.push_str(&format!(", and {} more", items.len() - 10));
        }
        return Err(Error::usage(format!(
            "This erases for good {count} item(s) of the trash ({files} file(s), {bytes} bytes): {names}. It cannot be undone. Repeat with --confirm."
        )));
    }
    for item in &items {
        // Only a direct child of a trash folder is ever erased.
        if basename(&dirname(&item.path)) != TRASH_DIR {
            return Err(Error::internal(format!("not in a trash: {}", item.path)));
        }
        let gone = if is_dir(&item.path) && !std::fs::symlink_metadata(&item.path)?.is_symlink() {
            std::fs::remove_dir_all(&item.path)
        } else {
            std::fs::remove_file(&item.path)
        };
        match gone {
            Err(error) if error.kind() != std::io::ErrorKind::NotFound => return Err(error.into()),
            _ => {}
        }
    }
    forget(&items)?;
    Ok(TrashErased { erased: items.into_iter().map(|i| ErasedItem { id: i.id, name: i.name, path: i.path }).collect(), items: count, files, bytes })
}

/// Erases the named items of the trash for good.
pub fn delete_trash(homes: &[String], names: &[String], confirmed: bool) -> Result<TrashErased> {
    erase(find(homes, names)?, confirmed)
}

/// Erases everything in the trash for good, or what was removed before `limit` (a time as it is written in JSON).
pub fn empty_trash(homes: &[String], limit: Option<String>, confirmed: bool) -> Result<TrashErased> {
    let items = list_trash(homes)?.into_iter().filter(|item| match (&limit, &item.removed) {
        (None, _) => true,
        (Some(limit), Some(removed)) => removed < limit,
        (Some(_), None) => false,
    });
    erase(items.collect(), confirmed)
}
