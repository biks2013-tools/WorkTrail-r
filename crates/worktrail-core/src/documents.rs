//! Port of src/documents.ts — the documents of a node: `_documents/` (what the tool writes), the files of the
//! node marked as documents, and the saved attachments marked as documents; their folders, their lines of
//! versions and their History. `makeDocument` and `newDocument` (Word, Excel, PowerPoint) wait for the Office
//! writer.

use crate::annotations::note_of;
use crate::brand::EXECUTABLE;
use crate::emails::read_emails;
use crate::errors::{Error, Result};
use crate::files::{check_name, files_of_role, is_text_file};
use crate::json::js_order;
use crate::paths::{SEP, basename, dirname, exists, extname, is_dir, join, join_tidy, relative};
use crate::ports::iso_of;
use crate::store::{Cx, TreeNode, to_trash};
use crate::text::{compare, js_sort, js_trim, nfc, norm, safe_name};
use serde_json::Value;
use std::collections::HashMap;
use worktrail_contract::*;

pub const DOCUMENTS_DIR: &str = "_documents";

struct DocFile {
    name: String,
    file: String,
    location: &'static str,
    sent: Value,
    folder: String,
}

pub fn key_of(node: &TreeNode, file: &str) -> String {
    nfc(&relative(&node.dir, file).split(SEP).collect::<Vec<_>>().join("/"))
}

/// The names in a folder with whether each is a file, a folder or neither (a link), as the system lists them.
fn listed(dir: &str) -> Result<Vec<(String, bool, bool)>> {
    let mut out = Vec::new();
    for entry in std::fs::read_dir(dir)? {
        let entry = entry?;
        let kind = entry.file_type()?;
        out.push((entry.file_name().to_string_lossy().into_owned(), kind.is_file(), kind.is_dir()));
    }
    Ok(out)
}

fn kept_name(name: &str) -> bool {
    !name.starts_with('.') && !name.starts_with('_')
}

fn strings(node: &TreeNode, key: &str) -> Vec<String> {
    node.data.strings(key)
}

fn record(node: &TreeNode, key: &str) -> Vec<(String, Value)> {
    node.data.0.get(key).and_then(Value::as_object).map(|o| o.iter().map(|(k, v)| (k.clone(), v.clone())).collect()).unwrap_or_default()
}

fn lines_of(node: &TreeNode) -> Vec<Vec<String>> {
    match node.data.0.get("documentVersions") {
        Some(Value::Array(lines)) => lines.iter().map(|l| l.as_array().map(|l| l.iter().filter_map(|k| k.as_str().map(str::to_string)).collect()).unwrap_or_default()).collect(),
        _ => Vec::new(),
    }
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

/// The files that are a node's documents: those in `_documents`, the files of the node's own folders that the
/// user marked as documents, directly or through a folder above them, and the attachments marked as documents.
fn document_files(node: &TreeNode) -> Result<Vec<DocFile>> {
    let mut out = Vec::new();
    let mut known: Vec<String> = Vec::new();

    fn walk(out: &mut Vec<DocFile>, known: &mut Vec<String>, dir: &str, folder: &str) -> Result<()> {
        if !exists(dir) {
            return Ok(());
        }
        for (name, is_file, is_folder) in listed(dir)? {
            if !kept_name(&name) {
                continue;
            }
            if is_file {
                out.push(DocFile { file: join(dir, &name), name, location: "documents", sent: Value::Null, folder: folder.to_string() });
            } else if is_folder {
                let path = nfc(&if folder.is_empty() { name.clone() } else { format!("{folder}/{name}") });
                known.push(path.clone());
                walk(out, known, &join(dir, &name), &path)?;
            }
        }
        Ok(())
    }

    walk(&mut out, &mut known, &join(&node.dir, DOCUMENTS_DIR), "")?;
    // A link is in the folder the node's data names, as long as that folder is there.
    let assigned = node.data.0.get("documentFolders").and_then(Value::as_object);
    let folder_of = |file: &str| -> String {
        assigned.and_then(|a| a.get(&key_of(node, file))).and_then(Value::as_str).filter(|folder| known.iter().any(|k| k == folder)).unwrap_or("").to_string()
    };
    for (path, file) in files_of_role(node, "document") {
        out.push(DocFile { folder: folder_of(&file), name: path, file, location: "folder", sent: Value::Null });
    }
    for entry in read_emails(node)? {
        let Some(Value::Array(attachments)) = entry.email.get("attachments") else { continue };
        for a in attachments {
            let rel = a.get("file").and_then(Value::as_str).unwrap_or("");
            let file = join_tidy(&entry.dir, rel);
            if a.get("document") == Some(&Value::Bool(true)) && !rel.is_empty() && exists(&file) {
                out.push(DocFile {
                    name: a.get("name").and_then(Value::as_str).unwrap_or("").to_string(),
                    folder: folder_of(&file),
                    file,
                    location: "attachment",
                    sent: entry.email.get("sent").cloned().unwrap_or(Value::Null),
                });
            }
        }
    }
    Ok(out)
}

pub fn read_documents(node: &TreeNode) -> Result<Vec<DocumentRow>> {
    let old = strings(node, "historyDocuments");
    let files = document_files(node)?;
    // The lines of versions, with only what is a document now: a line left with one document is no line.
    let here: HashMap<String, String> = files.iter().map(|f| (key_of(node, &f.file), f.file.clone())).collect();
    let mut places: HashMap<String, DocumentVersion> = HashMap::new();
    for line in lines_of(node) {
        let kept: Vec<&String> = line.iter().filter(|key| here.contains_key(*key)).collect();
        if kept.len() < 2 {
            continue;
        }
        for (index, key) in kept.iter().enumerate() {
            places.insert(
                (*key).clone(),
                DocumentVersion {
                    number: index + 1,
                    of: kept.len(),
                    previous: if index == 0 { None } else { Some(here[kept[index - 1]].clone()) },
                    next: if index == kept.len() - 1 { None } else { Some(here[kept[index + 1]].clone()) },
                },
            );
        }
    }
    let mut rows = Vec::new();
    for f in files {
        let stat = std::fs::metadata(&f.file)?;
        let key = key_of(node, &f.file);
        rows.push(DocumentRow {
            node: node.path.clone(),
            size: stat.len(),
            modified: stat.modified().map(iso_of)?,
            sent: f.sent,
            text: is_text_file(&f.name),
            location: f.location.to_string(),
            note: note_of(node, &f.file),
            archived: old.contains(&key),
            folder: f.folder,
            version: places.get(&key).cloned(),
            name: f.name,
            file: f.file,
        });
    }
    rows.sort_by(|a, b| compare(&a.name, &b.name));
    Ok(rows)
}

pub fn count_documents(node: &TreeNode) -> Result<usize> {
    Ok(document_files(node)?.len())
}

/// The documents as `node show` lists them: name, size and time of change, by name.
pub fn shown_documents(node: &TreeNode) -> Result<Vec<ShownDocument>> {
    Ok(read_documents(node)?.into_iter().map(|d| ShownDocument { name: d.name, size: d.size, modified: d.modified }).collect())
}

/// Puts documents of the node in its History, or takes them out: a mark by the document's path from the node's
/// folder, whatever kind of document it is. Nothing moves; marks of documents that are gone are dropped.
pub fn archive_documents(node: &mut TreeNode, documents: &[DocumentRow], archived: bool) -> DocumentsArchived {
    let mut kept = unique(strings(node, "historyDocuments").into_iter().filter(|path| exists(&join_tidy(&node.dir, path))));
    for d in documents {
        let key = key_of(node, &d.file);
        if archived {
            if !kept.contains(&key) {
                kept.push(key);
            }
        } else {
            kept.retain(|k| *k != key);
        }
    }
    js_sort(&mut kept);
    if kept.is_empty() { node.data.delete("historyDocuments") } else { node.data.set("historyDocuments", Value::from(kept)) }
    DocumentsArchived { node: node.path.clone(), archived, documents: documents.iter().map(|d| d.name.clone()).collect() }
}

/// A document of the node by its file name, or by a part of the name that only one document has.
pub fn find_document(node: &TreeNode, arg: &str) -> Result<DocumentRow> {
    let documents = read_documents(node)?;
    let wanted = norm(arg);
    let exact: Vec<&DocumentRow> = documents.iter().filter(|d| norm(&d.name) == wanted).collect();
    let found = if exact.is_empty() { documents.iter().filter(|d| norm(&d.name).contains(&wanted)).collect() } else { exact };
    match found.len() {
        0 => Err(Error::not_found(format!("\"{}\" has no document matching \"{arg}\".", node.path))),
        1 => Ok(found[0].clone()),
        _ => Err(Error::conflict(format!("\"{arg}\" matches several documents: {}.", found.iter().map(|d| d.name.as_str()).collect::<Vec<_>>().join(", ")))),
    }
}

/// A document by its name in the node, or by its full path (what an app has of a document).
pub fn named_document(node: &TreeNode, documents: &[DocumentRow], name: &str) -> Result<DocumentRow> {
    match documents.iter().find(|d| d.file == name) {
        Some(found) => Ok(found.clone()),
        None => find_document(node, name),
    }
}

/// Writes a text document of the node. An existing one is replaced only with `overwrite`.
pub fn write_document(node: &TreeNode, name: &str, content: &str, overwrite: bool, folder: Option<&str>) -> Result<DocumentWritten> {
    let text = if content.ends_with('\n') { content.to_string() } else { format!("{content}\n") };
    put_document(node, name, text.as_bytes(), overwrite, folder)
}

fn bad_name(name: &str) -> Error {
    Error::usage(format!("\"{name}\" cannot be used as a document name (no \"/\", \":\" or \"\\\", and it cannot start with \".\" or \"_\")."))
}

/// Saves `content` as the document `name` of the node; an existing one is replaced only with `overwrite`, where
/// it is. With `folder`, a new document is made in that folder of the node's documents (it must be there).
pub fn put_document(node: &TreeNode, name: &str, content: &[u8], overwrite: bool, folder: Option<&str>) -> Result<DocumentWritten> {
    let clean = safe_name(name, 120);
    if clean.is_empty() || clean != js_trim(&nfc(name)) {
        return Err(bad_name(name));
    }
    if extname(&clean).is_empty() {
        return Err(Error::usage(format!("The document name needs an extension, for example \"{clean}.md\".")));
    }
    let dir = join(&node.dir, DOCUMENTS_DIR);
    let existing = read_documents(node)?.into_iter().find(|d| norm(&d.name) == norm(&clean));
    if let Some(existing) = &existing {
        if existing.location == "folder" {
            return Err(Error::conflict(format!(
                "\"{}\" is a file of the node's own folder, not a document the tool wrote; it is never replaced. Choose another name.",
                existing.name
            )));
        }
        if existing.location == "attachment" {
            return Err(Error::conflict(format!(
                "\"{}\" is an attachment of a saved email that is marked as a document; it is never replaced. Choose another name.",
                existing.name
            )));
        }
        if !overwrite {
            return Err(Error::conflict(format!("\"{}\" already has a document \"{}\". Use --overwrite to replace it.", node.path, existing.name)));
        }
    }
    let into = match folder.filter(|f| !js_trim(f).is_empty()) {
        Some(folder) => Some(find_document_folder(node, folder)?),
        None => None,
    };
    if let (Some(existing), Some(into)) = (&existing, &into)
        && existing.folder != into.path {
            let place = if existing.folder.is_empty() { "no folder".to_string() } else { format!("the folder \"{}\"", existing.folder) };
            return Err(Error::conflict(format!("\"{}\" is in {place}, not in \"{}\". Move it first: {EXECUTABLE} doc move", existing.name, into.path)));
        }
    std::fs::create_dir_all(&dir)?;
    let file = match &existing {
        Some(existing) => existing.file.clone(),
        None => join(into.as_ref().map(|f| f.file.as_str()).unwrap_or(&dir), &clean),
    };
    std::fs::write(&file, content)?;
    let document = read_documents(node)?.into_iter().find(|d| d.file == file).ok_or_else(|| Error::internal(format!("{file} is not a document after it was written")))?;
    Ok(DocumentWritten { document, replaced: existing.is_some() })
}

pub fn document_text(document: &DocumentRow) -> Result<String> {
    if !document.text {
        return Err(Error::usage(format!("\"{}\" is not a text document; open the file: {}", document.name, document.file)));
    }
    Ok(String::from_utf8_lossy(&std::fs::read(&document.file)?).into_owned())
}

/// Gives a document of the node another name. Only one that stands on its own, in `_documents`: a file of the
/// folder shown as a document is renamed as a file (`file rename`), and an attachment keeps the name it came
/// with. A new name without the document's extension gets it, so the kind of file never changes. Its note
/// follows it.
pub fn rename_document(node: &mut TreeNode, name: &str, new_name: &str) -> Result<DocumentRenamed> {
    let document = find_document(node, name)?;
    if document.location == "folder" {
        return Err(Error::usage(format!(
            "\"{}\" is a file of the node's own folder shown as a document. Rename it as a file: {EXECUTABLE} file rename \"{}\" \"{}\" <new-name>",
            document.name, node.path, document.name
        )));
    }
    if document.location == "attachment" {
        return Err(Error::usage(format!("\"{}\" is an attachment of a saved email shown as a document: it keeps the name it came with.", document.name)));
    }
    let extension = extname(&document.name);
    let composed = nfc(new_name);
    let typed = js_trim(&composed);
    let wanted = if !extension.is_empty() && !typed.to_lowercase().ends_with(&extension.to_lowercase()) { format!("{typed}{extension}") } else { typed.to_string() };
    let clean = safe_name(&wanted, 120);
    if typed.is_empty() || clean != wanted {
        return Err(bad_name(new_name));
    }
    if clean == document.name {
        return Err(Error::usage(format!("\"{}\" already has that name.", document.name)));
    }
    if let Some(taken) = read_documents(node)?.into_iter().find(|d| d.file != document.file && norm(&d.name) == norm(&clean)) {
        return Err(Error::conflict(format!("\"{}\" already has a document \"{}\".", node.path, taken.name)));
    }
    // It stays in the folder it is in.
    let target = join(&dirname(&document.file), &clean);
    // A change of letter case only is the same entry on a case-insensitive disk, and is allowed.
    if exists(&target) && document.name.to_lowercase() != clean.to_lowercase() {
        return Err(Error::conflict(format!("There is already a \"{clean}\" in the node's documents.")));
    }
    let was = key_of(node, &document.file);
    std::fs::rename(&document.file, &target)?;
    // Its note follows it, and it stays where it was shown (History).
    let now = key_of(node, &target);
    rekey(node, &|path| if path == was { now.clone() } else { path.to_string() });
    let row = read_documents(node)?.into_iter().find(|d| d.file == target).ok_or_else(|| Error::internal(format!("{target} is not a document after the rename")))?;
    Ok(DocumentRenamed { document: row, from: document.name })
}

// Folders of the node's documents.

/// Applies `change` to the path of every note, History mark and folder assignment of the node.
fn rekey(node: &mut TreeNode, change: &dyn Fn(&str) -> String) {
    for key in ["itemNotes", "documentFolders"] {
        if node.data.0.get(key).is_some_and(Value::is_object) {
            let changed: Object = record(node, key).into_iter().map(|(path, value)| (change(&path), value)).collect();
            node.data.set(key, Value::Object(js_order(changed)));
        }
    }
    if node.data.0.get("historyDocuments").is_some_and(Value::is_array) {
        let mut list = unique(strings(node, "historyDocuments").iter().map(|p| change(p)));
        js_sort(&mut list);
        node.data.set("historyDocuments", Value::from(list));
    }
    if node.data.0.get("documentVersions").is_some_and(Value::is_array) {
        let lines: Vec<Value> = lines_of(node).into_iter().map(|line| Value::from(line.iter().map(|p| change(p)).collect::<Vec<_>>())).collect();
        node.data.set("documentVersions", Value::Array(lines));
    }
}

/// Keeps only the assignments of links that are still there, to folders that are still there.
fn tidy_assignments(node: &mut TreeNode) -> Result<()> {
    let folders: Vec<String> = read_document_folders(node)?.into_iter().map(|f| f.path).collect();
    let mut kept: Vec<(String, Value)> =
        record(node, "documentFolders").into_iter().filter(|(path, folder)| folder.as_str().is_some_and(|f| folders.iter().any(|k| k == f)) && exists(&join_tidy(&node.dir, path))).collect();
    kept.sort_by(|a, b| compare(&a.0, &b.0));
    if kept.is_empty() { node.data.delete("documentFolders") } else { node.data.set("documentFolders", Value::Object(js_order(kept.into_iter().collect()))) }
    Ok(())
}

/// A folder path as typed ("Contracts / 2026") in the one form it is kept in: NFC, "/" between names the tree allows.
fn folder_path(given: &str) -> Result<String> {
    let parts = given.split('/').map(js_trim).filter(|part| !part.is_empty()).map(check_name).collect::<Result<Vec<_>>>()?;
    if parts.is_empty() {
        return Err(Error::usage("The folder needs a name."));
    }
    Ok(parts.join("/"))
}

/// The folders of the node's documents: the folders under `_documents`, at any depth, empty ones too. They are
/// real folders; a document kept in `_documents` is in one on disk, a link is in one as data.
pub fn read_document_folders(node: &TreeNode) -> Result<Vec<DocumentFolderRow>> {
    let mut rows = Vec::new();

    fn walk(rows: &mut Vec<DocumentFolderRow>, node: &TreeNode, dir: &str, folder: &str) -> Result<()> {
        if !exists(dir) {
            return Ok(());
        }
        for (name, _, is_folder) in listed(dir)? {
            if !is_folder || !kept_name(&name) {
                continue;
            }
            let path = nfc(&if folder.is_empty() { name.clone() } else { format!("{folder}/{name}") });
            rows.push(DocumentFolderRow { node: node.path.clone(), path: path.clone(), name: nfc(&name), documents: 0, file: join(dir, &name) });
            walk(rows, node, &join(dir, &name), &path)?;
        }
        Ok(())
    }

    walk(&mut rows, node, &join(&node.dir, DOCUMENTS_DIR), "")?;
    let files = document_files(node)?;
    for row in &mut rows {
        row.documents = files.iter().filter(|f| f.folder == row.path).count();
    }
    rows.sort_by(|a, b| compare(&a.path, &b.path));
    Ok(rows)
}

/// A folder of the node's documents by its path, or by its name when only one folder has it.
pub fn find_document_folder(node: &TreeNode, given: &str) -> Result<DocumentFolderRow> {
    let folders = read_document_folders(node)?;
    let wanted = norm(&given.split('/').map(js_trim).filter(|part| !part.is_empty()).collect::<Vec<_>>().join("/"));
    let exact: Vec<&DocumentFolderRow> = folders.iter().filter(|f| norm(&f.path) == wanted).collect();
    let found = if exact.is_empty() { folders.iter().filter(|f| norm(&f.name) == wanted).collect() } else { exact };
    match found.len() {
        0 => Err(Error::not_found(format!("\"{}\" has no folder \"{given}\" among its documents. Make it with: {EXECUTABLE} doc folder add", node.path))),
        1 => Ok(found[0].clone()),
        _ => Err(Error::conflict(format!("\"{given}\" names several folders: {}. Give the path.", found.iter().map(|f| f.path.as_str()).collect::<Vec<_>>().join(", ")))),
    }
}

/// Makes a folder among the node's documents ("Contracts/2026" makes the ones above it too).
pub fn add_document_folder(node: &TreeNode, given: &str) -> Result<DocumentFolderRow> {
    let path = folder_path(given)?;
    if let Some(taken) = read_document_folders(node)?.into_iter().find(|f| norm(&f.path) == norm(&path)) {
        return Err(Error::conflict(format!("\"{}\" already has the folder \"{}\" among its documents.", node.path, taken.path)));
    }
    // The folders above it that are there are used as they are named (their letters may differ in case).
    let mut dir = join(&node.dir, DOCUMENTS_DIR);
    let mut made = String::new();
    for part in path.split('/') {
        let next = if made.is_empty() { part.to_string() } else { format!("{made}/{part}") };
        let existing = read_document_folders(node)?.into_iter().find(|f| norm(&f.path) == norm(&next));
        (made, dir) = match existing {
            Some(existing) => (existing.path, existing.file),
            None => (next, join(&dir, part)),
        };
        if exists(&dir) && !is_dir(&dir) {
            return Err(Error::conflict(format!("There is a document named \"{part}\" there; a folder cannot have its name.")));
        }
        std::fs::create_dir_all(&dir)?;
    }
    read_document_folders(node)?.into_iter().find(|f| f.file == dir).ok_or_else(|| Error::internal(format!("{dir} is not a folder of the documents after it was made")))
}

fn above(path: &str) -> &str {
    path.rfind('/').map(|at| &path[..at]).unwrap_or("")
}

/// Gives a folder another name, where it is. What is in it stays in it, and notes, History and links follow.
pub fn rename_document_folder(node: &mut TreeNode, given: &str, new_name: &str) -> Result<DocumentFolderRenamed> {
    let folder = find_document_folder(node, given)?;
    let name = check_name(new_name)?;
    if name == folder.name {
        return Err(Error::usage(format!("\"{}\" already has that name.", folder.path)));
    }
    let target = join(&dirname(&folder.file), &name);
    if exists(&target) && folder.name.to_lowercase() != name.to_lowercase() {
        return Err(Error::conflict(format!("There is already a \"{name}\" there.")));
    }
    let path = if folder.path.contains('/') { format!("{}/{name}", above(&folder.path)) } else { name };
    std::fs::rename(&folder.file, &target)?;
    moved(node, &folder.path, &path);
    tidy_assignments(node)?;
    let row = read_document_folders(node)?.into_iter().find(|f| f.path == path).ok_or_else(|| Error::internal(format!("\"{path}\" is not a folder of the documents after the rename")))?;
    Ok(DocumentFolderRenamed { folder: row, from: folder.path })
}

/// After the folder `from` became `to` on disk: the paths kept in the node's data follow.
fn moved(node: &mut TreeNode, from: &str, to: &str) {
    let (was, now) = (format!("{DOCUMENTS_DIR}/{from}/"), format!("{DOCUMENTS_DIR}/{to}/"));
    rekey(node, &|path| match path.strip_prefix(&was) {
        Some(rest) => format!("{now}{rest}"),
        None => path.to_string(),
    });
    if let Some(Value::Object(folders)) = node.data.0.get_mut("documentFolders") {
        for (_, folder) in folders.iter_mut() {
            let Some(text) = folder.as_str() else { continue };
            if text == from {
                *folder = Value::from(to);
            } else if let Some(rest) = text.strip_prefix(&format!("{from}/")) {
                *folder = Value::from(format!("{to}/{rest}"));
            }
        }
    }
}

/// Removes a folder of the node's documents. Nothing is deleted: what is in it (documents and folders) goes to
/// the folder above it, links too, and only then the empty folder is taken away. Refused, with nothing moved,
/// when the folder above already has something of the same name. A file the system left in it goes to the trash.
pub fn remove_document_folder(cx: &Cx, node: &mut TreeNode, given: &str, trash_root: &str) -> Result<DocumentFolderRemoved> {
    let folder = find_document_folder(node, given)?;
    let parent = dirname(&folder.file);
    let parent_path = above(&folder.path).to_string();
    let entries = listed(&folder.file)?;
    let kept: Vec<&(String, bool, bool)> = entries.iter().filter(|e| kept_name(&e.0)).collect();
    if let Some(clash) = kept.iter().find(|e| exists(&join(&parent, &e.0))) {
        let place = if parent_path.is_empty() { "the documents outside every folder".to_string() } else { format!("\"{parent_path}\"") };
        return Err(Error::conflict(format!("\"{}\" is in \"{}\" and also in {place}. Rename one of them first.", clash.0, folder.path)));
    }
    let links = record(node, "documentFolders").iter().filter(|(_, f)| f.as_str() == Some(folder.path.as_str())).count();
    for (name, _, is_folder) in kept.iter().map(|e| (*e).clone()) {
        let (from, to) = (join(&folder.file, &name), join(&parent, &name));
        // The keys are taken before the move: afterwards the first is not there to be named.
        let (was, now) = (key_of(node, &from), key_of(node, &to));
        std::fs::rename(&from, &to)?;
        if is_folder {
            moved(node, &format!("{}/{name}", folder.path), &if parent_path.is_empty() { name.clone() } else { format!("{parent_path}/{name}") });
        } else {
            rekey(node, &|path| if path == was { now.clone() } else { path.to_string() });
        }
    }
    if let Some(Value::Object(folders)) = node.data.0.get_mut("documentFolders") {
        let here: Vec<String> = folders.iter().filter(|(_, f)| f.as_str() == Some(folder.path.as_str())).map(|(path, _)| path.clone()).collect();
        for path in here {
            if parent_path.is_empty() {
                folders.shift_remove(&path);
            } else {
                folders.insert(path, Value::from(parent_path.clone()));
            }
        }
    }
    for (name, _, _) in entries.iter().filter(|e| !kept_name(&e.0)) {
        to_trash(cx, trash_root, &join(&folder.file, name))?;
    }
    std::fs::remove_dir(&folder.file)?;
    tidy_assignments(node)?;
    Ok(DocumentFolderRemoved { node: node.path.clone(), removed: folder.path, moved_up: kept.len() + links, to: if parent_path.is_empty() { None } else { Some(parent_path) } })
}

/// Puts documents of the node in a folder of its documents (`to`), or in none. A document kept in `_documents`
/// moves on disk, never onto something that is there and never out of `_documents`; a link (a file of the node,
/// an attachment) stays where it is and only the node's data says which folder shows it. Everything is checked
/// before anything moves.
pub fn move_documents(node: &mut TreeNode, documents: &[DocumentRow], to: Option<&str>) -> Result<DocumentsMoved> {
    let folder = match to {
        Some(to) => Some(find_document_folder(node, to)?),
        None => None,
    };
    let dir = folder.as_ref().map(|f| f.file.clone()).unwrap_or_else(|| join(&node.dir, DOCUMENTS_DIR));
    let folder_now = folder.as_ref().map(|f| f.path.as_str()).unwrap_or("");
    let mut distinct: Vec<&DocumentRow> = Vec::new();
    for d in documents {
        if !distinct.iter().any(|e| e.file == d.file) {
            distinct.push(d);
        }
    }
    let mut plan: Vec<(&DocumentRow, Option<String>)> = Vec::new();
    for d in distinct.iter().filter(|d| d.folder != folder_now) {
        let target = (d.location == "documents").then(|| join(&dir, basename(&d.file)));
        if target.as_ref().is_some_and(|t| exists(t)) {
            let place = match &folder {
                Some(folder) => format!("\"{}\"", folder.path),
                None => "the documents outside every folder".to_string(),
            };
            return Err(Error::conflict(format!("There is already a \"{}\" in {place}.", basename(&d.file))));
        }
        plan.push((d, target));
    }
    let names: Vec<String> = plan.iter().filter(|p| p.1.is_some()).map(|p| basename(&p.0.file).to_lowercase()).collect();
    if unique(names.clone()).len() != names.len() {
        return Err(Error::conflict("Two of these documents have the same file name and cannot be in one folder."));
    }
    for (document, target) in &plan {
        let key = key_of(node, &document.file);
        match (target, &folder) {
            (Some(target), _) => {
                let now = key_of(node, target);
                std::fs::rename(&document.file, target)?;
                rekey(node, &|path| if path == key { now.clone() } else { path.to_string() });
            }
            (None, Some(folder)) => {
                let mut assigned: Object = record(node, "documentFolders").into_iter().collect();
                assigned.insert(key, Value::from(folder.path.clone()));
                node.data.set("documentFolders", Value::Object(js_order(assigned)));
            }
            (None, None) => {
                if let Some(Value::Object(assigned)) = node.data.0.get_mut("documentFolders") {
                    assigned.shift_remove(&key);
                }
            }
        }
    }
    tidy_assignments(node)?;
    Ok(DocumentsMoved {
        node: node.path.clone(),
        folder: folder.map(|f| f.path),
        moved: plan.iter().map(|p| p.0.name.clone()).collect(),
        already: distinct.len() - plan.len(),
    })
}

// Lines of versions: documents the user linked one after the other, to show how a document went on.

/// The lines as they stand: only documents that are there, only lines of two or more. Written back as such.
fn version_lines(node: &TreeNode) -> Result<Vec<Vec<String>>> {
    let here: Vec<String> = document_files(node)?.iter().map(|f| key_of(node, &f.file)).collect();
    Ok(lines_of(node).into_iter().map(|line| line.into_iter().filter(|key| here.contains(key)).collect::<Vec<_>>()).filter(|line| line.len() > 1).collect())
}

fn keep_lines(node: &mut TreeNode, lines: Vec<Vec<String>>) {
    let kept: Vec<Value> = lines.into_iter().filter(|line| line.len() > 1).map(Value::from).collect();
    if kept.is_empty() { node.data.delete("documentVersions") } else { node.data.set("documentVersions", Value::Array(kept)) }
}

/// The node's lines of versions, each oldest first.
pub fn read_version_lines(node: &TreeNode) -> Result<Vec<VersionLine>> {
    let documents = read_documents(node)?;
    // As upstream's map by file: a file listed twice counts once, where it first stood, with what came last.
    let mut by_file: Vec<&DocumentRow> = Vec::new();
    for d in &documents {
        match by_file.iter().position(|e| e.file == d.file) {
            Some(at) => by_file[at] = d,
            None => by_file.push(d),
        }
    }
    let find = |file: &str| by_file.iter().find(|d| d.file == file).copied();
    let mut lines = Vec::new();
    for first in by_file.iter().filter(|d| d.version.as_ref().is_some_and(|v| v.number == 1)) {
        let mut versions: Vec<&DocumentRow> = Vec::new();
        let mut at = Some(*first);
        while let Some(d) = at {
            versions.push(d);
            // A line cannot come back to itself, but a file that names one must not hold the program.
            if versions.len() > by_file.len() {
                break;
            }
            at = d.version.as_ref().and_then(|v| v.next.as_deref()).and_then(find);
        }
        lines.push(VersionLine {
            node: node.path.clone(),
            latest: versions.last().map(|d| d.name.clone()).unwrap_or_default(),
            versions: versions
                .iter()
                .map(|d| VersionStep {
                    number: d.version.as_ref().map(|v| v.number).unwrap_or(0),
                    name: d.name.clone(),
                    file: d.file.clone(),
                    date: if d.sent.is_null() { Value::from(d.modified.clone()) } else { d.sent.clone() },
                    location: d.location.clone(),
                    folder: d.folder.clone(),
                    archived: d.archived,
                })
                .collect(),
        });
    }
    lines.sort_by(|a, b| compare(&a.latest, &b.latest));
    Ok(lines)
}

/// Links documents of the node as versions, in the order given: each is the version after the one before it.
/// Any kind of document; nothing moves or changes on disk. A document is in one line at most: the next one is
/// put right after the one before it when it is in no line, a line that starts with it is joined on when the one
/// before ends its own line, and anything else (it is already a version somewhere in a line) is refused, with
/// nothing changed.
pub fn link_versions(node: &mut TreeNode, documents: &[DocumentRow]) -> Result<VersionsLinked> {
    if documents.len() < 2 {
        return Err(Error::usage("Give the earlier document and then the later one (or several, oldest first)."));
    }
    let mut lines = version_lines(node)?;
    for pair in documents.windows(2) {
        let (before, after) = (&pair[0], &pair[1]);
        let (a, b) = (key_of(node, &before.file), key_of(node, &after.file));
        if a == b {
            return Err(Error::usage(format!("\"{}\" cannot be a version of itself.", before.name)));
        }
        let line_of = |lines: &Vec<Vec<String>>, key: &String| lines.iter().position(|line| line.contains(key));
        let (line_a, line_b) = (line_of(&lines, &a), line_of(&lines, &b));
        let place = |line: &Vec<String>, key: &String| line.iter().position(|k| k == key).unwrap_or(0);
        match (line_a, line_b) {
            (Some(la), Some(lb)) if la == lb => {
                if place(&lines[la], &b) == place(&lines[la], &a) + 1 {
                    continue; // Already so.
                }
                return Err(Error::conflict(format!(
                    "\"{}\" and \"{}\" are already in one line of versions, in another order. Take one out first: {EXECUTABLE} doc version unlink",
                    before.name, after.name
                )));
            }
            // Right after the earlier one, also when that one already has a later version.
            (None, None) => lines.push(vec![a, b]),
            (Some(la), None) => {
                let at = place(&lines[la], &a) + 1;
                lines[la].insert(at, b);
            }
            (la, Some(lb)) if lines[lb][0] == b && la.is_none_or(|la| lines[la].last() == Some(&a)) => {
                // The line that starts with the later one goes on from the earlier one.
                let mut joined = la.map(|la| lines[la].clone()).unwrap_or_else(|| vec![a.clone()]);
                joined.extend(lines[lb].clone());
                let mut index = 0;
                lines.retain(|_| {
                    index += 1;
                    Some(index - 1) != la && index - 1 != lb
                });
                lines.push(joined);
            }
            (_, Some(lb)) => {
                return Err(Error::conflict(format!(
                    "\"{}\" is already version {} of {} in a line of versions. Take it out first: {EXECUTABLE} doc version unlink",
                    after.name,
                    place(&lines[lb], &b) + 1,
                    lines[lb].len()
                )));
            }
        }
    }
    keep_lines(node, lines);
    let line = read_version_lines(node)?.into_iter().find(|l| l.versions.iter().any(|v| v.file == documents[0].file));
    Ok(VersionsLinked { node: node.path.clone(), linked: documents.iter().map(|d| d.name.clone()).collect(), line: line.map(|l| l.versions).unwrap_or_default() })
}

/// Takes documents out of their lines of versions; the ones before and after each join. Nothing else changes.
pub fn unlink_versions(node: &mut TreeNode, documents: &[DocumentRow]) -> Result<VersionsUnlinked> {
    let keys: Vec<String> = documents.iter().map(|d| key_of(node, &d.file)).collect();
    let lines = version_lines(node)?;
    let was_in: Vec<bool> = keys.iter().map(|key| lines.iter().any(|line| line.contains(key))).collect();
    keep_lines(node, lines.into_iter().map(|line| line.into_iter().filter(|key| !keys.contains(key)).collect()).collect());
    let names = |wanted: bool| documents.iter().zip(&was_in).filter(|(_, was)| **was == wanted).map(|(d, _)| d.name.clone()).collect();
    Ok(VersionsUnlinked { node: node.path.clone(), unlinked: names(true), not_in_a_line: names(false) })
}

/// Makes a Word, Excel or PowerPoint document of the node from text: Markdown for .docx, JSON for the other two.
/// `now` is the moment written into the file. Port of `makeDocument`.
pub fn make_document(svg: &dyn crate::ports::Svg, now: &str, node: &TreeNode, name: &str, source: &str, overwrite: bool, folder: Option<&str>) -> Result<DocumentWritten> {
    use worktrail_office::ooxml_write::{OfficeSpecError, office_format, office_parts, pack};
    let Some(format) = office_format(name) else { return Err(not_office(name)) };
    // A failure of the tree while a picture is loaded is kept as it is; the writer only hears that it failed.
    let failed: std::cell::RefCell<Option<Error>> = std::cell::RefCell::new(None);
    let pictures = |picture: &str| {
        crate::pictures::load_picture(svg, node, picture).map_err(|error| {
            let message = error.message.clone();
            *failed.borrow_mut() = Some(error);
            OfficeSpecError(message)
        })
    };
    let parts = office_parts(format, source, &title_of(name), &pictures, now);
    if let Some(error) = failed.into_inner() {
        return Err(error);
    }
    put_document(node, name, &pack(&parts.map_err(|error| Error::usage(error.0))?), overwrite, folder)
}

/// Makes an empty Word, Excel or PowerPoint document of the node, for the user to open and fill in. A name
/// without one of the three extensions is refused; a name that is taken is never replaced. Port of `newDocument`.
pub fn new_document(now: &str, node: &TreeNode, name: &str, folder: Option<&str>) -> Result<DocumentRow> {
    use worktrail_office::ooxml_write::{empty_office_parts, office_format, pack};
    let Some(format) = office_format(name) else { return Err(not_office(name)) };
    let wanted = norm(js_trim(&nfc(name)));
    if let Some(taken) = read_documents(node)?.iter().find(|d| norm(&d.name) == wanted) {
        return Err(Error::conflict(format!("\"{}\" already has a document \"{}\". Choose another name.", node.path, taken.name)));
    }
    let parts = empty_office_parts(format, &title_of(name), now).map_err(|error| Error::usage(error.0))?;
    Ok(put_document(node, name, &pack(&parts), false, folder)?.document)
}

fn not_office(name: &str) -> Error {
    Error::usage(format!("\"{name}\" is not a Word, Excel or PowerPoint name: it ends in .docx, .xlsx or .pptx."))
}

/// The name without folders and extension: the title a made file gets when what it holds gives none.
fn title_of(name: &str) -> String {
    let base = crate::paths::basename(name);
    base[..base.len() - extname(base).len()].to_string()
}
