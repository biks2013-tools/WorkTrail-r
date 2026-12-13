//! Port of src/work.ts — working folders: what is made only on the way to a result (a diagram's SVG, pictures of
//! pages, drafts) goes into `<node>/_work/<task>/`, not among the documents or into the node's own folder. The
//! tree keeps `_` names for itself, so it is not listed with the files and never becomes a node. A task's folder
//! is moved to the trash when the task is done (`work clear`).

use crate::errors::{Error, Result};
use crate::paths::{exists, join};
use crate::store::{Cx, TreeNode, to_trash};
use crate::text::{compare, js_trim, nfc, safe_name};
use worktrail_contract::{WorkCleared, WorkFile, WorkTask, WorkWritten};

pub const WORK_DIR: &str = "_work";

fn checked(value: &str, what: &str) -> Result<String> {
    let clean = safe_name(value, 80);
    if clean.is_empty() || clean != js_trim(&nfc(value)) {
        return Err(Error::usage(format!("\"{value}\" cannot be used as a {what} (no \"/\", \":\" or \"\\\", and it cannot start with \".\" or \"_\").")));
    }
    Ok(clean)
}

/// The folder of a task (which must be a name), whether it is there or not.
pub fn work_folder(node: &TreeNode, task: &str) -> Result<String> {
    Ok(join(&join(&node.dir, WORK_DIR), &checked(task, "task name")?))
}

fn row(node: &TreeNode, task: &str, name: &str) -> Result<WorkFile> {
    let file = join(&join(&join(&node.dir, WORK_DIR), task), name);
    Ok(WorkFile { task: task.to_string(), name: name.to_string(), path: format!("{WORK_DIR}/{task}/{name}"), size: std::fs::metadata(&file)?.len(), file })
}

/// Writes a file into a task's folder (made when needed); replacing one needs `overwrite`.
pub fn write_work(node: &TreeNode, task: &str, name: &str, content: &[u8], overwrite: bool) -> Result<WorkWritten> {
    let dir = work_folder(node, task)?;
    let clean = checked(name, "file name")?;
    let file = join(&dir, &clean);
    let there = exists(&file);
    if there && !overwrite {
        return Err(Error::conflict(format!("The working folder \"{WORK_DIR}/{task}\" already has \"{clean}\". Use --overwrite to replace it.")));
    }
    std::fs::create_dir_all(&dir)?;
    std::fs::write(&file, content)?;
    Ok(WorkWritten { file: row(node, &safe_name(task, 80), &clean)?, replaced: there })
}

/// The names in a folder that are folders (or files) themselves, not links, and do not start with a dot.
fn names(dir: &str, folders: bool) -> Result<Vec<String>> {
    let mut out = Vec::new();
    for entry in std::fs::read_dir(dir)? {
        let entry = entry?;
        let kind = entry.file_type()?;
        let name = entry.file_name().to_string_lossy().into_owned();
        if (if folders { kind.is_dir() } else { kind.is_file() }) && !name.starts_with('.') {
            out.push(name);
        }
    }
    out.sort_by(|a, b| compare(a, b));
    Ok(out)
}

/// The node's working folders and their files.
pub fn list_work(node: &TreeNode) -> Result<Vec<WorkTask>> {
    let base = join(&node.dir, WORK_DIR);
    if !exists(&base) {
        return Ok(Vec::new());
    }
    names(&base, true)?
        .into_iter()
        .map(|task| Ok(WorkTask { files: names(&join(&base, &task), false)?.iter().map(|name| row(node, &task, name)).collect::<Result<_>>()?, task }))
        .collect()
}

/// Moves a task's folder to the trash; the empty `_work` folder is taken away after the last one.
pub fn clear_work(cx: &Cx, node: &TreeNode, task: &str, trash_root: &str) -> Result<WorkCleared> {
    let dir = work_folder(node, task)?;
    if !exists(&dir) {
        return Err(Error::not_found(format!("\"{}\" has no working folder \"{WORK_DIR}/{task}\".", node.path)));
    }
    let mut files = 0;
    for entry in std::fs::read_dir(&dir)? {
        if !entry?.file_name().to_string_lossy().starts_with('.') {
            files += 1;
        }
    }
    let moved_to = to_trash(cx, trash_root, &dir)?;
    let base = join(&node.dir, WORK_DIR);
    if std::fs::read_dir(&base)?.next().is_none() {
        std::fs::remove_dir(&base)?;
    }
    Ok(WorkCleared { node: node.path.clone(), task: task.to_string(), files, moved_to })
}
