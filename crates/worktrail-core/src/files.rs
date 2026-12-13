//! Port of src/files.ts — the user's files and folders under a node and their marks (document, meeting, email,
//! attachment), kept in `node.json`.

use crate::brand::EXECUTABLE;
use crate::emails::{read_emails, same_path};
use crate::errors::{Error, Result};
use crate::json::js_order;
use crate::paths::{basename, dirname, exists, extname, is_absolute, is_dir, join, join_tidy, relative};
use crate::ports::iso_of;
use crate::store::{Cx, MARKER, NODE_FILE, NOTES_FILE, RELEASED_FILE, TreeNode, is_reserved, list_dirs, own_file_names, save_node, to_trash};
use crate::text::{js_sort, js_trim, nfc};
use serde_json::Value;
use std::collections::HashMap;
use worktrail_contract::{AttachmentCopied, FileMoved, FileRemoved, FileRow, Object};

/// What a file or a folder of a node can be marked as.
pub const ROLES: [&str; 4] = ["document", "meeting", "email", "attachment"];

const TEXT_EXTENSIONS: &[&str] = &[
    ".md", ".markdown", ".txt", ".csv", ".tsv", ".json", ".yaml", ".yml", ".html", ".htm", ".xml", ".log", ".ini", ".toml", ".tex",
    // code
    ".js", ".mjs", ".cjs", ".jsx", ".ts", ".mts", ".cts", ".tsx", ".py", ".swift", ".sh", ".bash", ".zsh", ".css", ".scss", ".sql",
    ".go", ".rs", ".java", ".kt", ".c", ".h", ".cpp", ".hpp", ".cs", ".rb", ".php", ".r", ".lua", ".pl", ".ps1",
];

pub fn is_text_file(name: &str) -> bool {
    TEXT_EXTENSIONS.contains(&extname(name).to_lowercase().as_str())
}

#[derive(Clone)]
pub struct Found {
    pub path: String,
    pub name: String,
    /// "file" or "folder".
    pub kind: &'static str,
    pub depth: usize,
    pub file: String,
    /// What it counts as: its own mark, or the mark of the nearest folder above it.
    pub role: Option<String>,
    pub marked: Option<String>,
    pub hidden: bool,
    pub hidden_here: bool,
}

pub fn walk(node: &TreeNode) -> Vec<Found> {
    let marks = node.data.0.get("files").and_then(Value::as_object);
    let hidden_paths = node.data.strings("hiddenFiles");
    let mark_of = |path: &str| marks.and_then(|m| m.get(&nfc(path))).and_then(Value::as_str).map(str::to_string);
    let mut out = Vec::new();

    #[allow(clippy::too_many_arguments)]
    fn visit(out: &mut Vec<Found>, mark_of: &dyn Fn(&str) -> Option<String>, hidden_paths: &[String], dir: &str, prefix: &str, depth: usize, above: Option<String>, above_hidden: bool) {
        // A folder that cannot be read has nothing to show.
        let Ok(listed) = list_dirs(dir) else { return };
        let folders: Vec<String> = listed.into_iter().filter(|n| !is_reserved(n) && !exists(&join(&join(dir, n), NODE_FILE))).collect();
        let Ok(files) = own_file_names(dir) else { return };
        for name in folders {
            let path = format!("{prefix}{name}");
            let marked = mark_of(&path);
            let hidden_here = hidden_paths.contains(&nfc(&path));
            let role = marked.clone().or_else(|| above.clone());
            let file = join(dir, &name);
            out.push(Found { path: path.clone(), name, kind: "folder", depth, file: file.clone(), role: role.clone(), marked, hidden: above_hidden || hidden_here, hidden_here });
            visit(out, mark_of, hidden_paths, &file, &format!("{path}/"), depth + 1, role, above_hidden || hidden_here);
        }
        for name in files {
            let path = format!("{prefix}{name}");
            let marked = mark_of(&path);
            let hidden_here = hidden_paths.contains(&nfc(&path));
            let role = marked.clone().or_else(|| above.clone());
            out.push(Found { path, file: join(dir, &name), name, kind: "file", depth, role, marked, hidden: above_hidden || hidden_here, hidden_here });
        }
    }

    visit(&mut out, &mark_of, &hidden_paths, &node.dir, "", 0, None, false);
    out
}

/// The files (not folders) that count as `role`, without reading their sizes: (path from the node, file).
pub fn files_of_role(node: &TreeNode, role: &str) -> Vec<(String, String)> {
    if node.data.0.get("files").and_then(Value::as_object).is_none_or(|m| m.is_empty()) {
        return Vec::new();
    }
    walk(node).into_iter().filter(|f| f.kind == "file" && f.role.as_deref() == Some(role)).map(|f| (f.path, f.file)).collect()
}

pub fn clean_path(path: &str) -> String {
    nfc(&path.split('/').map(js_trim).filter(|s| !s.is_empty()).collect::<Vec<_>>().join("/"))
}

/// `--as`: a role, or `None` for "none".
pub fn parse_role(value: Option<&str>) -> Result<Option<&'static str>> {
    let Some(value) = value else {
        return Err(Error::usage(format!("--as is required: {}, or none.", ROLES.join(", "))));
    };
    if value == "none" {
        return Ok(None);
    }
    ROLES.iter().find(|role| **role == value).copied().map(Some).ok_or_else(|| Error::usage(format!("--as must be one of {}, or none.", ROLES.join(", "))))
}

pub fn list_files(node: &TreeNode) -> Result<Vec<FileRow>> {
    let notes = node.data.0.get("itemNotes").and_then(Value::as_object);
    walk(node)
        .into_iter()
        .map(|f| {
            let stat = std::fs::metadata(&f.file)?;
            Ok(FileRow {
                node: node.path.clone(),
                size: if f.kind == "file" { stat.len() } else { 0 },
                modified: stat.modified().map(iso_of)?,
                note: notes.and_then(|n| n.get(&nfc(&f.path))).and_then(Value::as_str).map(str::to_string),
                text: f.kind == "file" && is_text_file(&f.name),
                path: f.path,
                name: f.name,
                kind: f.kind.to_string(),
                depth: f.depth,
                role: f.role,
                marked: f.marked,
                hidden: f.hidden,
                hidden_here: f.hidden_here,
                file: f.file,
            })
        })
        .collect()
}

fn entries(node: &TreeNode, key: &str) -> Vec<(String, Value)> {
    node.data.0.get(key).and_then(Value::as_object).map(|o| o.iter().map(|(k, v)| (k.clone(), v.clone())).collect()).unwrap_or_default()
}

/// `node.data[key] = record`, or `delete node.data[key]` when the record is empty.
fn put_record(node: &mut TreeNode, key: &str, record: Object) {
    if record.is_empty() { node.data.delete(key) } else { node.data.set(key, Value::Object(js_order(record))) }
}

/// The same for a list.
fn put_list(node: &mut TreeNode, key: &str, list: Vec<String>) {
    if list.is_empty() { node.data.delete(key) } else { node.data.set(key, Value::from(list)) }
}

fn unique(items: impl IntoIterator<Item = String>) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for item in items {
        if !out.contains(&item) {
            out.push(item);
        }
    }
    out
}

fn known(node: &TreeNode) -> HashMap<String, Found> {
    walk(node).into_iter().map(|f| (nfc(&f.path), f)).collect()
}

fn must_have(node: &TreeNode, all: &HashMap<String, Found>, wanted: &[String]) -> Result<()> {
    match wanted.iter().find(|path| !all.contains_key(*path)) {
        Some(path) => Err(Error::not_found(format!("\"{}\" has no file or folder \"{path}\".", node.path))),
        None => Ok(()),
    }
}

/// Marks files or folders of the node (paths from its folder), or with `None` takes their mark away. What is
/// under a marked folder counts as the same unless it has a mark of its own. Marks of files that are no longer
/// there are dropped.
pub fn mark_files(cx: &Cx, node: &mut TreeNode, paths: &[String], role: Option<&str>) -> Result<Vec<FileRow>> {
    let all = known(node);
    let wanted: Vec<String> = paths.iter().map(|p| clean_path(p)).collect();
    must_have(node, &all, &wanted)?;
    let mut marks: Object = entries(node, "files").into_iter().filter(|(path, _)| all.contains_key(path)).collect();
    for path in &wanted {
        match role {
            None => {
                marks.shift_remove(path);
            }
            Some(role) => {
                marks.insert(path.clone(), Value::from(role));
            }
        }
    }
    put_record(node, "files", marks);
    save_node(cx, node)?;
    Ok(list_files(node)?.into_iter().filter(|f| wanted.contains(&nfc(&f.path))).collect())
}

/// Hides files or folders of the node, or shows them again. Hiding is about what lists show: a hidden file keeps
/// its mark and is still found by search. Entries of files that are no longer there are dropped.
pub fn hide_files(cx: &Cx, node: &mut TreeNode, paths: &[String], hidden: bool) -> Result<Vec<FileRow>> {
    let all = known(node);
    let wanted: Vec<String> = paths.iter().map(|p| clean_path(p)).collect();
    must_have(node, &all, &wanted)?;
    let mut kept = unique(node.data.strings("hiddenFiles").into_iter().filter(|path| all.contains_key(path)));
    for path in &wanted {
        if hidden {
            if !kept.contains(path) {
                kept.push(path.clone());
            }
        } else {
            kept.retain(|k| k != path);
        }
    }
    js_sort(&mut kept);
    put_list(node, "hiddenFiles", kept);
    save_node(cx, node)?;
    Ok(list_files(node)?.into_iter().filter(|f| wanted.contains(&nfc(&f.path))).collect())
}

/// Applies `change` to every path the node keeps about its files (marks, hidden, History of documents, notes,
/// folders and lines of versions of documents): a new path, or `None` to drop the entry.
pub fn rewrite_paths(node: &mut TreeNode, change: &dyn Fn(&str) -> Option<String>) {
    for key in ["files", "hiddenFiles", "historyDocuments", "itemNotes", "documentFolders"] {
        if matches!(key, "hiddenFiles" | "historyDocuments") {
            let mut list = unique(node.data.strings(key).iter().filter_map(|path| change(path)));
            js_sort(&mut list);
            put_list(node, key, list);
        } else {
            let mut record = Object::new();
            for (path, value) in entries(node, key) {
                if let Some(next) = change(&path) {
                    record.insert(next, value);
                }
            }
            put_record(node, key, record);
        }
    }
    // A line of versions keeps a renamed or moved file; one that is gone leaves it, and a line of one is no line.
    let lines: Vec<Value> = match node.data.0.get("documentVersions") {
        Some(Value::Array(lines)) => lines
            .iter()
            .map(|line| line.as_array().map(|l| l.iter().filter_map(|p| p.as_str().and_then(change)).collect::<Vec<_>>()).unwrap_or_default())
            .filter(|line| line.len() > 1)
            .map(Value::from)
            .collect(),
        _ => Vec::new(),
    };
    if lines.is_empty() { node.data.delete("documentVersions") } else { node.data.set("documentVersions", Value::Array(lines)) }
}

/// A name a file or folder of the user may have: not empty, no path in it, not one the tree keeps for itself.
pub fn check_name(given: &str) -> Result<String> {
    let composed = nfc(given);
    let name = js_trim(&composed);
    if name.is_empty() || name == "." || name == ".." || name.chars().any(|c| matches!(c, '/' | '\\' | ':' | '\u{0}'..='\u{1f}')) {
        return Err(Error::usage(format!("\"{given}\" cannot be a file name: it is empty or has /, \\, : or a control character in it.")));
    }
    if is_reserved(name) || name.starts_with("~$") || [NODE_FILE, NOTES_FILE, RELEASED_FILE, MARKER].contains(&name) {
        return Err(Error::usage(format!(
            "\"{name}\" is a name the tree keeps for itself (names that start with \"_\" or \".\", {NODE_FILE}, {NOTES_FILE})."
        )));
    }
    Ok(name.to_string())
}

/// Makes a folder under the node (`path` from the node's folder; the folders above it are made too). A real
/// folder on disk. Never inside a folder that is a node of its own.
pub fn make_folder(node: &TreeNode, path: &str) -> Result<FileRow> {
    let parts = path.split('/').map(js_trim).filter(|s| !s.is_empty()).map(check_name).collect::<Result<Vec<_>>>()?;
    if parts.is_empty() {
        return Err(Error::usage("The folder needs a name."));
    }
    let mut dir = node.dir.clone();
    for (index, part) in parts.iter().enumerate() {
        dir = join(&dir, part);
        if !exists(&dir) {
            continue;
        }
        let so_far = parts[..=index].join("/");
        if !is_dir(&dir) {
            return Err(Error::conflict(format!("\"{so_far}\" is a file.")));
        }
        if exists(&join(&dir, NODE_FILE)) {
            return Err(Error::conflict(format!("\"{so_far}\" is a node of its own; make the folder in that node.")));
        }
        if index == parts.len() - 1 {
            return Err(Error::conflict(format!("\"{}\" already has a folder \"{}\".", node.path, parts.join("/"))));
        }
    }
    std::fs::create_dir_all(&dir)?;
    let wanted = parts.join("/");
    list_files(node)?.into_iter().find(|f| nfc(&f.path) == wanted).ok_or_else(|| Error::not_found(format!("\"{wanted}\" is not there after it was made.")))
}

fn place(target: &str) -> String {
    if target.is_empty() { "the node's folder".to_string() } else { format!("\"{target}\"") }
}

fn under(path: &str, folder: &str) -> bool {
    path.strip_prefix(folder).is_some_and(|rest| rest.starts_with('/'))
}

/// Moves files or folders of the node into a folder of the same node (`to` from the node's folder; "" or "/" is
/// the node's own folder). They keep their names; marks, hidden entries and notes follow them. Everything is
/// checked before anything moves: nothing lands on something that is there, and no folder goes into itself.
pub fn move_files(cx: &Cx, node: &mut TreeNode, paths: &[String], to: &str) -> Result<(String, Vec<FileMoved>)> {
    let all = known(node);
    let target = clean_path(to);
    let target_dir = if target.is_empty() { Some(node.dir.clone()) } else { all.get(&target).filter(|f| f.kind == "folder").map(|f| f.file.clone()) };
    let Some(target_dir) = target_dir else {
        return Err(Error::not_found(format!("\"{}\" has no folder \"{target}\". Make it with: {EXECUTABLE} file mkdir", node.path)));
    };
    let wanted = unique(paths.iter().map(|p| clean_path(p)));
    must_have(node, &all, &wanted)?;
    let tops: Vec<&String> = wanted.iter().filter(|path| !wanted.iter().any(|other| under(path, other))).collect();
    struct Step {
        from: String,
        to: String,
        file: String,
        target: String,
    }
    let mut plan = Vec::new();
    for from in tops {
        let found = &all[from];
        if dirname(&found.file) == target_dir {
            return Err(Error::usage(format!("\"{from}\" is already in {}.", place(&target))));
        }
        if found.kind == "folder" && (target == *from || under(&target, from)) {
            return Err(Error::usage(format!("The folder \"{from}\" cannot be moved into itself.")));
        }
        if exists(&join(&target_dir, &found.name)) {
            return Err(Error::conflict(format!("There is already a \"{}\" in {}. Rename one of them first.", found.name, place(&target))));
        }
        let dest = if target.is_empty() { found.name.clone() } else { format!("{target}/{}", found.name) };
        plan.push(Step { from: from.clone(), to: dest, file: found.file.clone(), target: join(&target_dir, &found.name) });
    }
    if unique(plan.iter().map(|p| p.to.to_lowercase())).len() != plan.len() {
        return Err(Error::conflict("Two of these have the same name and cannot be in one folder."));
    }
    for step in &plan {
        std::fs::rename(&step.file, &step.target)?;
    }
    rewrite_paths(node, &|p| match plan.iter().find(|s| p == s.from || under(p, &s.from)) {
        Some(step) => Some(format!("{}{}", step.to, &p[step.from.len()..])),
        None => Some(p.to_string()),
    });
    save_node(cx, node)?;
    Ok((target, plan.into_iter().map(|s| FileMoved { from: s.from, to: s.to }).collect()))
}

/// Copies a file to a place where nothing is: it never replaces.
pub fn copy_new(from: &str, to: &str) -> Result<()> {
    std::fs::OpenOptions::new().write(true).create_new(true).open(to)?;
    if let Err(error) = std::fs::copy(from, to) {
        // The place was taken by this call only: a copy that failed leaves nothing there.
        let _ = std::fs::remove_file(to);
        return Err(error.into());
    }
    Ok(())
}

/// Copies saved attachments of the node's emails (given by their path: absolute, or from the node's folder) into
/// a folder of the node. The emails keep their attachments: this only adds files. Everything is checked before
/// anything is copied: nothing lands on a file that is there, and no two copies have one name.
pub fn copy_attachments(node: &TreeNode, files: &[String], to: &str) -> Result<(String, Vec<AttachmentCopied>)> {
    let target = clean_path(to);
    let folder = if target.is_empty() { None } else { walk(node).into_iter().find(|f| nfc(&f.path) == target) };
    if !target.is_empty() && folder.as_ref().is_none_or(|f| f.kind != "folder") {
        return Err(Error::not_found(format!("\"{}\" has no folder \"{target}\". Make it with: {EXECUTABLE} file mkdir", node.path)));
    }
    let target_dir = folder.map(|f| f.file).unwrap_or_else(|| node.dir.clone());
    let emails = read_emails(node)?;
    let mut plan: Vec<(AttachmentCopied, String, String)> = Vec::new();
    'next: for path in unique(files.iter().map(|file| if is_absolute(file) { file.clone() } else { join_tidy(&node.dir, file) })) {
        for entry in &emails {
            let attachments = entry.email.get("attachments").and_then(Value::as_array);
            let Some(attachment) = attachments.and_then(|all| {
                all.iter().find(|a| a.get("file").and_then(Value::as_str).is_some_and(|file| !file.is_empty() && same_path(&join_tidy(&entry.dir, file), &path)))
            }) else {
                continue;
            };
            if !exists(&path) {
                let name = attachment.get("name").and_then(Value::as_str).unwrap_or("undefined");
                return Err(Error::not_found(format!("The file of the attachment \"{name}\" is not on disk.")));
            }
            let name = check_name(&nfc(basename(&path)))?;
            if exists(&join(&target_dir, &name)) {
                return Err(Error::conflict(format!("There is already a \"{name}\" in {}.", place(&target))));
            }
            let dest = if target.is_empty() { name.clone() } else { format!("{target}/{name}") };
            plan.push((AttachmentCopied { email: entry.email.get("key").cloned(), to: dest, name: name.clone() }, path, join(&target_dir, &name)));
            continue 'next;
        }
        return Err(Error::not_found(format!("\"{}\" has no saved attachment \"{}\".", node.path, relative(&node.dir, &path))));
    }
    if unique(plan.iter().map(|p| p.0.name.to_lowercase())).len() != plan.len() {
        return Err(Error::conflict("Two of these attachments have the same name and cannot be in one folder."));
    }
    for (_, from, file) in &plan {
        copy_new(from, file)?;
    }
    Ok((target, plan.into_iter().map(|p| p.0).collect()))
}

/// Renames a file or a folder of the node where it is (same folder, new name). Its mark and hidden entry, and
/// those of what is in a renamed folder, follow it. Refuses a name that is taken, that has a path in it, or that
/// the tree keeps for itself.
pub fn rename_file(cx: &Cx, node: &mut TreeNode, path: &str, new_name: &str) -> Result<(String, String, FileRow)> {
    let from = clean_path(path);
    let Some(found) = walk(node).into_iter().find(|f| nfc(&f.path) == from) else {
        return Err(Error::not_found(format!("\"{}\" has no file or folder \"{from}\".", node.path)));
    };
    let name = check_name(new_name)?;
    let target = join(&dirname(&found.file), &name);
    // A change of letter case only is the same entry on a case-insensitive disk, and is allowed.
    if exists(&target) && found.name.to_lowercase() != name.to_lowercase() {
        return Err(Error::usage(format!("There is already a \"{name}\" next to \"{}\".", found.name)));
    }
    if found.name == name {
        return Err(Error::usage(format!("\"{from}\" already has that name.")));
    }
    std::fs::rename(&found.file, &target)?;
    let mut parts: Vec<&str> = from.split('/').collect();
    parts.pop();
    parts.push(&name);
    let to = parts.join("/");
    rewrite_paths(node, &|p| if p == from { Some(to.clone()) } else if under(p, &from) { Some(format!("{to}{}", &p[from.len()..])) } else { Some(p.to_string()) });
    save_node(cx, node)?;
    let file = list_files(node)?.into_iter().find(|f| nfc(&f.path) == to).ok_or_else(|| Error::not_found(format!("\"{to}\" is not there after the rename.")))?;
    Ok((from, to, file))
}

/// Moves files or folders of the node to the trash folder under `trash_root`; nothing is erased. A path inside
/// a folder that is also given goes with the folder. Their marks and hidden entries are dropped.
pub fn remove_files(cx: &Cx, node: &mut TreeNode, paths: &[String], trash_root: &str) -> Result<Vec<FileRemoved>> {
    let all = known(node);
    let wanted = unique(paths.iter().map(|p| clean_path(p)));
    must_have(node, &all, &wanted)?;
    let tops: Vec<String> = wanted.iter().filter(|path| !wanted.iter().any(|other| under(path, other))).cloned().collect();
    let mut moved = Vec::new();
    for path in &tops {
        moved.push(FileRemoved { moved_to: to_trash(cx, trash_root, &all[path].file)?, path: path.clone() });
    }
    rewrite_paths(node, &|p| if tops.iter().any(|gone| p == gone || under(p, gone)) { None } else { Some(p.to_string()) });
    save_node(cx, node)?;
    Ok(moved)
}
