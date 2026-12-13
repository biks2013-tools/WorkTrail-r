//! Port of src/bringIn.ts — files from outside brought into a node: `file add` copies files and folders into the
//! node's own folder or a folder of it, `doc add` copies files among its documents (`_documents`). Copies only:
//! the source is never changed, nothing that is there is ever replaced (a taken name is refused, or with
//! `keep_both` the copy gets the next free name, "Report 2.pdf"), and everything is checked before anything is
//! copied.

use crate::brand::EXECUTABLE;
use crate::errors::{Error, Result};
use crate::files::{check_name, clean_path, copy_new, list_files};
use crate::paths::{SEP, basename, exists, extname, join, relative, resolve};
use crate::store::{MARKER, NODE_FILE, RELEASED_FILE, TreeNode};
use crate::text::nfc;
use crate::documents::{put_document, read_documents};
use worktrail_contract::{AddedFile, DocumentAdded, DocumentsAdded, FilesAdded};

fn norm(name: &str) -> String {
    nfc(name).to_lowercase()
}

/// "Report.pdf" → "Report 2.pdf", "Report 3.pdf"…: the first that `taken` does not hold.
pub fn free_name(name: &str, taken: &dyn Fn(&str) -> bool) -> Result<String> {
    if !taken(name) {
        return Ok(name.to_string());
    }
    let ext = extname(name);
    let stem = &name[..name.len() - ext.len()];
    (2..10_000).map(|n| format!("{stem} {n}{ext}")).find(|next| !taken(next)).ok_or_else(|| Error::conflict(format!("No free name was found for \"{name}\".")))
}

pub struct Source {
    pub from: String,
    pub name: String,
    pub folder: bool,
}

pub fn source(given: &str) -> Result<Source> {
    let from = resolve(given);
    if !exists(&from) {
        return Err(Error::not_found(format!("There is nothing at \"{given}\".")));
    }
    let info = std::fs::symlink_metadata(&from)?;
    if info.is_symlink() {
        return Err(Error::usage(format!("\"{given}\" is a link to something else; give the file itself.")));
    }
    if !info.is_file() && !info.is_dir() {
        return Err(Error::usage(format!("\"{given}\" is neither a file nor a folder.")));
    }
    Ok(Source { name: basename(&from).to_string(), folder: info.is_dir(), from })
}

#[derive(Default)]
struct Inside {
    files: Vec<String>,
    folders: Vec<String>,
    skipped: usize,
}

/// The files of a folder to copy, from the folder: names the tree keeps for itself stop it, dot files are left out.
fn inside(dir: &str, prefix: &str, out: &mut Inside) -> Result<()> {
    for entry in std::fs::read_dir(dir)? {
        let entry = entry?;
        let name = entry.file_name().to_string_lossy().into_owned();
        let path = if prefix.is_empty() { name.clone() } else { format!("{prefix}/{name}") };
        if [NODE_FILE, RELEASED_FILE, MARKER].contains(&name.as_str()) {
            return Err(Error::usage(format!("\"{dir}\" is a node of a tree (it holds {name}); a node is not copied into another.")));
        }
        let kind = entry.file_type()?;
        if name.starts_with('.') || kind.is_symlink() || (!kind.is_file() && !kind.is_dir()) {
            out.skipped += 1;
            continue;
        }
        check_name(&name)?;
        if kind.is_dir() {
            out.folders.push(path.clone());
            // Upstream lists a folder's files, then its folders, after the folder itself.
            let mut below = Inside::default();
            inside(&join(dir, &name), &path, &mut below)?;
            out.files.extend(below.files);
            out.folders.extend(below.folders);
            out.skipped += below.skipped;
        } else {
            out.files.push(path);
        }
    }
    Ok(())
}

/// Copies files and folders from outside into the node's folder, or into a folder of it (`to`; "" or "/": the
/// node's own).
pub fn add_files(node: &TreeNode, given: &[String], to: &str, keep_both: bool) -> Result<FilesAdded> {
    let target = clean_path(to);
    let target_dir = if target.is_empty() { Some(node.dir.clone()) } else { list_files(node)?.into_iter().find(|f| f.kind == "folder" && nfc(&f.path) == target).map(|f| f.file) };
    let Some(target_dir) = target_dir else {
        return Err(Error::not_found(format!("\"{}\" has no folder \"{target}\". Make it with: {EXECUTABLE} file mkdir", node.path)));
    };
    let mut taken: Vec<String> = Vec::new();
    for entry in std::fs::read_dir(&target_dir)? {
        taken.push(norm(&entry?.file_name().to_string_lossy()));
    }
    let mut plan: Vec<(Source, Option<Inside>)> = Vec::new();
    for one in given {
        let mut from = source(one)?;
        let wanted = check_name(&from.name)?;
        let name = free_name(&wanted, &|n| taken.contains(&norm(n)))?;
        if name != wanted && !keep_both {
            let place = if target.is_empty() { node.path.clone() } else { format!("{}/{target}", node.path) };
            return Err(Error::conflict(format!("\"{place}\" already has \"{}\". Nothing is replaced: use --keep-both to add it as \"{name}\".", from.name)));
        }
        taken.push(norm(&name));
        let within = relative(&from.from, &target_dir);
        if from.folder && (within.is_empty() || (!within.starts_with(&format!("..{SEP}")) && within != "..")) {
            return Err(Error::usage(format!("\"{}\" cannot be copied into itself.", from.name)));
        }
        let content = if from.folder {
            let mut content = Inside::default();
            inside(&from.from, "", &mut content)?;
            Some(content)
        } else {
            None
        };
        from.name = name;
        plan.push((from, content));
    }
    let mut added = Vec::new();
    for (item, content) in plan {
        let dest = join(&target_dir, &item.name);
        match &content {
            None => copy_new(&item.from, &dest)?,
            Some(content) => {
                std::fs::create_dir(&dest)?;
                for folder in &content.folders {
                    std::fs::create_dir_all(join(&dest, folder))?;
                }
                for file in &content.files {
                    copy_new(&join(&item.from, file), &join(&dest, file))?;
                }
            }
        }
        added.push(AddedFile {
            from: item.from,
            path: if target.is_empty() { item.name.clone() } else { format!("{target}/{}", item.name) },
            name: item.name,
            kind: if item.folder { "folder" } else { "file" }.to_string(),
            file: dest,
            files: content.as_ref().map(|c| c.files.len()),
            skipped: content.as_ref().map(|c| c.skipped),
        });
    }
    Ok(FilesAdded { node: node.path.clone(), to: target, added })
}

/// Copies files from outside among the node's documents (`_documents`), in a folder of them when one is named.
pub fn add_documents(node: &TreeNode, given: &[String], folder: Option<&str>, keep_both: bool) -> Result<DocumentsAdded> {
    // A document's name is one in the node, whatever its folder.
    let mut taken: Vec<String> = read_documents(node)?.iter().map(|d| norm(&d.name)).collect();
    let mut plan = Vec::new();
    for one in given {
        let mut from = source(one)?;
        if from.folder {
            return Err(Error::usage(format!("\"{}\" is a folder; documents are files. A folder goes into the node's files: {EXECUTABLE} file add", from.name)));
        }
        let wanted = nfc(&from.name);
        let name = free_name(&wanted, &|n| taken.contains(&norm(n)))?;
        if name != wanted && !keep_both {
            return Err(Error::conflict(format!(
                "\"{}\" already has a document \"{}\". Nothing is replaced: use --keep-both to add it as \"{name}\".",
                node.path, from.name
            )));
        }
        taken.push(norm(&name));
        from.name = name;
        plan.push(from);
    }
    // The first one checks the folder and the names' form before anything is written; a refusal there leaves nothing.
    let mut added = Vec::new();
    for item in plan {
        let row = put_document(node, &item.name, &std::fs::read(&item.from)?, false, folder)?.document;
        added.push(DocumentAdded { from: item.from, name: row.name, file: row.file, folder: row.folder });
    }
    Ok(DocumentsAdded { node: node.path.clone(), added })
}
