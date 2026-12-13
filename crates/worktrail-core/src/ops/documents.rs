//! The commands about a node's documents: `doc write / add / list / show / rename / remove / archive /
//! unarchive / move`, `doc folder …` and `doc version list / link / unlink`. Ports of their handlers in
//! src/main.ts, with `doc make`, `doc new` and `doc version changes`. `doc mail` is not here yet.

use super::Context;
use crate::brand::EXECUTABLE;
use crate::documents as docs;
use crate::errors::{Error, Result};
use crate::paths::{is_absolute, relative};
use crate::store::{NodeIx, Tree, load_tree, resolve_node, resolve_parent, save_node, subtree, to_trash, trash_home};
use crate::text::js_trim;
use crate::{bring_in, emails, files};
use worktrail_contract::*;

fn open(cx: &Context, node: &str) -> Result<(Tree, NodeIx)> {
    let tree = load_tree(&cx.config.root()?)?;
    let ix = resolve_node(&tree, node)?;
    Ok((tree, ix))
}

/// Where a text document comes from: a file, or text already read (standard input).
pub enum TextSource<'a> {
    File(&'a str),
    Text(&'a dyn Fn() -> Result<String>),
}

/// Writes a text document of the node; an existing one is replaced only with `overwrite`.
pub fn doc_write(cx: &Context, node: &str, name: &str, source: TextSource, overwrite: bool, folder: Option<&str>) -> Result<DocumentWritten> {
    let (mut tree, ix) = open(cx, node)?;
    if let TextSource::File(file) = &source
        && !crate::paths::exists(file) {
            return Err(Error::usage(format!("No such file: {file}")));
        }
    let lower = name.to_lowercase();
    if [".docx", ".xlsx", ".pptx"].iter().any(|ext| lower.ends_with(ext)) {
        return Err(Error::usage(format!("\"{name}\" is a Word, Excel or PowerPoint name: make it with doc make, from Markdown or JSON.")));
    }
    let content = match source {
        TextSource::File(file) => String::from_utf8_lossy(&std::fs::read(file)?).into_owned(),
        TextSource::Text(read) => read()?,
    };
    if js_trim(&content).is_empty() {
        return Err(Error::usage("The document is empty."));
    }
    let written = docs::write_document(tree.node(ix), name, &content, overwrite, folder)?;
    save_node(&cx.cx(), &mut tree.all[ix])?;
    Ok(written)
}

/// Copies files from outside among the node's documents; nothing is replaced.
pub fn doc_add(cx: &Context, node: &str, sources: &[String], folder: Option<&str>, keep_both: bool) -> Result<DocumentsAdded> {
    let (mut tree, ix) = open(cx, node)?;
    let added = bring_in::add_documents(tree.node(ix), sources, folder, keep_both)?;
    save_node(&cx.cx(), &mut tree.all[ix])?;
    Ok(added)
}

/// The documents of a node, or with `recursive` of it and every node under it; "/" is the whole tree.
pub fn doc_list(cx: &Context, node: &str, recursive: bool) -> Result<Vec<DocumentRow>> {
    let tree = load_tree(&cx.config.root()?)?;
    let nodes: Vec<NodeIx> = match resolve_parent(&tree, node)? {
        Some(start) if recursive => subtree(&tree, start),
        Some(start) => vec![start],
        None if recursive => (0..tree.all.len()).collect(),
        None => Vec::new(),
    };
    let mut out = Vec::new();
    for ix in nodes {
        out.extend(docs::read_documents(tree.node(ix))?);
    }
    Ok(out)
}

pub fn doc_show(cx: &Context, node: &str, name: &str) -> Result<DocumentShown> {
    let (tree, ix) = open(cx, node)?;
    let document = docs::find_document(tree.node(ix), name)?;
    let content = docs::document_text(&document)?;
    Ok(DocumentShown { document, content })
}

pub fn doc_folder_list(cx: &Context, node: &str) -> Result<Vec<DocumentFolderRow>> {
    let (tree, ix) = open(cx, node)?;
    docs::read_document_folders(tree.node(ix))
}

pub fn doc_folder_add(cx: &Context, node: &str, path: &str) -> Result<DocumentFolderRow> {
    let (tree, ix) = open(cx, node)?;
    docs::add_document_folder(tree.node(ix), path)
}

pub fn doc_folder_rename(cx: &Context, node: &str, folder: &str, new_name: &str) -> Result<DocumentFolderRenamed> {
    let (mut tree, ix) = open(cx, node)?;
    let renamed = docs::rename_document_folder(&mut tree.all[ix], folder, new_name)?;
    save_node(&cx.cx(), &mut tree.all[ix])?;
    Ok(renamed)
}

/// Removes a folder of the documents: what is in it goes to the folder above; nothing is deleted.
pub fn doc_folder_remove(cx: &Context, node: &str, folder: &str) -> Result<DocumentFolderRemoved> {
    let (mut tree, ix) = open(cx, node)?;
    let home = trash_home(&tree, ix);
    let removed = docs::remove_document_folder(&cx.cx(), &mut tree.all[ix], folder, &home)?;
    save_node(&cx.cx(), &mut tree.all[ix])?;
    Ok(removed)
}

fn named(tree: &Tree, ix: NodeIx, names: &[String]) -> Result<Vec<DocumentRow>> {
    let documents = docs::read_documents(tree.node(ix))?;
    names.iter().map(|name| docs::named_document(tree.node(ix), &documents, name)).collect()
}

/// Puts documents in a folder of the node's documents (`to`), or with `out` in none. Exactly one of the two.
pub fn doc_move(cx: &Context, node: &str, names: &[String], to: Option<&str>, out: bool) -> Result<DocumentsMoved> {
    if to.is_none() != out {
        return Err(Error::usage(format!("Usage: {EXECUTABLE} doc move <node> <name>... (--to <folder> | --out)")));
    }
    let (mut tree, ix) = open(cx, node)?;
    let documents = named(&tree, ix, names)?;
    let moved = docs::move_documents(&mut tree.all[ix], &documents, to)?;
    save_node(&cx.cx(), &mut tree.all[ix])?;
    Ok(moved)
}

pub fn doc_version_list(cx: &Context, node: &str) -> Result<Vec<VersionLine>> {
    let (tree, ix) = open(cx, node)?;
    docs::read_version_lines(tree.node(ix))
}

/// Links documents as versions, oldest first.
pub fn doc_version_link(cx: &Context, node: &str, names: &[String]) -> Result<VersionsLinked> {
    let (mut tree, ix) = open(cx, node)?;
    let documents = named(&tree, ix, names)?;
    let linked = docs::link_versions(&mut tree.all[ix], &documents)?;
    save_node(&cx.cx(), &mut tree.all[ix])?;
    Ok(linked)
}

pub fn doc_version_unlink(cx: &Context, node: &str, names: &[String]) -> Result<VersionsUnlinked> {
    let (mut tree, ix) = open(cx, node)?;
    let documents = named(&tree, ix, names)?;
    let unlinked = docs::unlink_versions(&mut tree.all[ix], &documents)?;
    save_node(&cx.cx(), &mut tree.all[ix])?;
    Ok(unlinked)
}

/// `doc archive` / `doc unarchive`: each document by its name in the node, or by its full path.
pub fn doc_history(cx: &Context, node: &str, names: &[String], archived: bool) -> Result<DocumentsArchived> {
    let (mut tree, ix) = open(cx, node)?;
    let all = docs::read_documents(tree.node(ix))?;
    let mut documents = Vec::new();
    for name in names {
        if !is_absolute(name) {
            documents.push(docs::find_document(tree.node(ix), name)?);
        } else {
            let found = all.iter().find(|d| d.file == *name);
            documents.push(found.cloned().ok_or_else(|| Error::not_found(format!("\"{name}\" is not a document of \"{}\".", tree.node(ix).path)))?);
        }
    }
    let answer = docs::archive_documents(&mut tree.all[ix], &documents, archived);
    save_node(&cx.cx(), &mut tree.all[ix])?;
    Ok(answer)
}

pub fn doc_rename(cx: &Context, node: &str, name: &str, new_name: &str) -> Result<DocumentRenamed> {
    let (mut tree, ix) = open(cx, node)?;
    let renamed = docs::rename_document(&mut tree.all[ix], name, new_name)?;
    save_node(&cx.cx(), &mut tree.all[ix])?;
    Ok(renamed)
}

/// Moves documents to the trash; without `confirmed` it says which and moves nothing. A file of the node marked
/// as a document goes as a file, an attachment as an attachment (its email remembers it).
pub fn doc_remove(cx: &Context, node: &str, names: &[String], confirmed: bool) -> Result<DocumentsRemoved> {
    let (mut tree, ix) = open(cx, node)?;
    let documents = names.iter().map(|name| docs::find_document(tree.node(ix), name)).collect::<Result<Vec<_>>>()?;
    let mut distinct: Vec<DocumentRow> = Vec::new();
    for d in documents {
        if !distinct.iter().any(|e| e.file == d.file) {
            distinct.push(d);
        }
    }
    if !confirmed {
        let what = if distinct.len() == 1 {
            format!("the document \"{}\"", distinct[0].name)
        } else {
            format!("{} documents ({})", distinct.len(), distinct.iter().map(|d| format!("\"{}\"", d.name)).collect::<Vec<_>>().join(", "))
        };
        return Err(Error::usage(format!("This moves {what} to the trash. Repeat with --confirm.")));
    }
    let home = trash_home(&tree, ix);
    let mut gone = Vec::new();
    for document in distinct {
        let moved_to = match document.location.as_str() {
            "folder" => {
                let path = relative(&tree.all[ix].dir, &document.file);
                files::remove_files(&cx.cx(), &mut tree.all[ix], &[path], &home)?.remove(0).moved_to
            }
            "attachment" => emails::remove_attachments(&cx.cx(), tree.node(ix), std::slice::from_ref(&document.file), &home)?.remove(0).moved_to,
            _ => to_trash(&cx.cx(), &home, &document.file)?,
        };
        gone.push(DocumentRemoved { node: document.node, removed: document.name, moved_to });
    }
    Ok(if names.len() == 1 { DocumentsRemoved::One(gone.remove(0)) } else { DocumentsRemoved::Many(gone) })
}

/// Makes a Word, Excel or PowerPoint document from Markdown or JSON; an existing one is replaced only with
/// `overwrite`.
pub fn doc_make(cx: &Context, node: &str, name: &str, source: TextSource, overwrite: bool, folder: Option<&str>) -> Result<DocumentWritten> {
    let (mut tree, ix) = open(cx, node)?;
    if let TextSource::File(file) = &source
        && !crate::paths::exists(file)
    {
        return Err(Error::usage(format!("No such file: {file}")));
    }
    let content = match source {
        TextSource::File(file) => String::from_utf8_lossy(&std::fs::read(file)?).into_owned(),
        TextSource::Text(read) => read()?,
    };
    if js_trim(&content).is_empty() {
        return Err(Error::usage("The document is empty."));
    }
    let made = docs::make_document(cx.svg, &cx.second(), tree.node(ix), name, &content, overwrite, folder)?;
    save_node(&cx.cx(), &mut tree.all[ix])?;
    Ok(made)
}

/// Makes an empty Word, Excel or PowerPoint document; a name that is taken is never replaced.
pub fn doc_new(cx: &Context, node: &str, name: &str, folder: Option<&str>) -> Result<DocumentRow> {
    let (mut tree, ix) = open(cx, node)?;
    let made = docs::new_document(&cx.second(), tree.node(ix), name, folder)?;
    save_node(&cx.cx(), &mut tree.all[ix])?;
    Ok(made)
}

/// What `doc version changes` is asked.
#[derive(Default)]
pub struct ChangesAsked<'a> {
    pub against: Option<&'a str>,
    /// "1,4,9-12": the parts whose text is given, of this version and of the earlier one's that are gone.
    pub pages: Option<&'a str>,
    pub removed: Option<&'a str>,
    pub pictures: bool,
    /// "3:2": a part of this version and a part of the earlier one, to see together.
    pub pair: Option<&'a str>,
}

pub fn doc_version_changes(cx: &Context, node: &str, name: &str, asked: &ChangesAsked) -> Result<serde_json::Value> {
    let pair = match asked.pair {
        None => None,
        Some(given) => {
            let numbers = js_trim(given).split_once(':').filter(|(n, m)| [n, m].iter().all(|d| !d.is_empty() && d.bytes().all(|b| b.is_ascii_digit())));
            match numbers {
                Some((n, m)) => Some((n.parse().unwrap_or(usize::MAX), m.parse().unwrap_or(usize::MAX))),
                None => return Err(Error::usage("--pair is two numbers with a colon: the part of this version, then the part of the earlier one (3:2).")),
            }
        }
    };
    let (tree, ix) = open(cx, node)?;
    let node = tree.node(ix);
    let soffice = || super::files::soffice(cx);
    let documents = docs::read_documents(node)?;
    let document = docs::named_document(node, &documents, name)?;
    let against = match asked.against {
        Some(against) => Some(docs::named_document(node, &documents, against)?),
        None => None,
    };
    let wanted = crate::page_pictures::page_list(asked.pages, "--pages")?;
    let gone = crate::page_pictures::page_list(asked.removed, "--removed")?;
    let studio = crate::page_pictures::Studio { pdf: cx.pdf, renderer: cx.renderer, soffice: &soffice, tool_dir: &cx.config.tool_dir, nodes: &tree.all };
    crate::version_changes::version_changes(cx.pdf, &cx.config.tool_dir, node, &documents, &document, against.as_ref(), &wanted, &gone, asked.pictures.then_some(&studio), pair)
}
