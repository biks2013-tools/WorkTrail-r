//! The commands about the user's files under a node: `file list / mark / hide / unhide / add / mkdir / move /
//! rename / remove / zip / unzip / show`, `annotate`, `attachment copy`, and the working folders (`work write /
//! list / clear`).
//! Ports of their handlers in src/main.ts.

use super::Context;
use crate::errors::{Error, Result};
use crate::store::{NodeIx, Tree, load_tree, resolve_node, resolve_parent, save_node, subtree, trash_home};
use crate::{annotations, archives, bring_in, content, files, work};
use worktrail_contract::*;

fn open(cx: &Context, node: &str) -> Result<(Tree, NodeIx)> {
    let tree = load_tree(&cx.config.root()?)?;
    let ix = resolve_node(&tree, node)?;
    Ok((tree, ix))
}

/// The files of a node, or with `recursive` of it and every node under it; "/" is the whole tree.
pub fn file_list(cx: &Context, node: &str, recursive: bool) -> Result<Vec<FileRow>> {
    let tree = load_tree(&cx.config.root()?)?;
    let nodes: Vec<NodeIx> = match resolve_parent(&tree, node)? {
        Some(start) if recursive => subtree(&tree, start),
        Some(start) => vec![start],
        None if recursive => (0..tree.all.len()).collect(),
        None => Vec::new(),
    };
    let mut out = Vec::new();
    for ix in nodes {
        out.extend(files::list_files(tree.node(ix))?);
    }
    Ok(out)
}

/// Marks files or folders as a role (`document`, `meeting`, `email`, `attachment`), or with "none" takes the mark away.
pub fn file_mark(cx: &Context, node: &str, paths: &[String], role: Option<&str>) -> Result<FilesMarked> {
    let (mut tree, ix) = open(cx, node)?;
    let role = files::parse_role(role)?;
    let marked = files::mark_files(&cx.cx(), &mut tree.all[ix], paths, role)?;
    Ok(FilesMarked { node: tree.all[ix].path.clone(), role: role.unwrap_or("none").to_string(), marked })
}

pub fn file_hide(cx: &Context, node: &str, paths: &[String]) -> Result<FilesHidden> {
    let (mut tree, ix) = open(cx, node)?;
    let hidden = files::hide_files(&cx.cx(), &mut tree.all[ix], paths, true)?;
    Ok(FilesHidden { node: tree.all[ix].path.clone(), hidden })
}

pub fn file_unhide(cx: &Context, node: &str, paths: &[String]) -> Result<FilesShown> {
    let (mut tree, ix) = open(cx, node)?;
    let shown = files::hide_files(&cx.cx(), &mut tree.all[ix], paths, false)?;
    Ok(FilesShown { node: tree.all[ix].path.clone(), shown })
}

/// The user's note on a file, folder, document, email or attachment of the node; an empty text takes it away.
pub fn annotate(cx: &Context, node: &str, path: &str, text: &str) -> Result<Annotated> {
    let (mut tree, ix) = open(cx, node)?;
    let (path, note) = annotations::annotate(&cx.cx(), &mut tree.all[ix], path, text)?;
    Ok(Annotated { node: tree.all[ix].path.clone(), path, note })
}

/// Copies files and folders from outside into the node; nothing is replaced and the sources are not changed.
pub fn file_add(cx: &Context, node: &str, sources: &[String], to: Option<&str>, keep_both: bool) -> Result<FilesAdded> {
    let (tree, ix) = open(cx, node)?;
    bring_in::add_files(tree.node(ix), sources, to.unwrap_or(""), keep_both)
}

pub fn file_mkdir(cx: &Context, node: &str, path: &str) -> Result<FileRow> {
    let (tree, ix) = open(cx, node)?;
    files::make_folder(tree.node(ix), path)
}

fn need_to(to: Option<&str>) -> Result<&str> {
    to.ok_or_else(|| Error::usage("--to is required: a folder of the node, or \"/\" for the node's own folder."))
}

pub fn file_move(cx: &Context, node: &str, paths: &[String], to: Option<&str>) -> Result<FilesMoved> {
    let to = need_to(to)?;
    let (mut tree, ix) = open(cx, node)?;
    let (to, moved) = files::move_files(&cx.cx(), &mut tree.all[ix], paths, to)?;
    Ok(FilesMoved { node: tree.all[ix].path.clone(), to, moved })
}

pub fn attachment_copy(cx: &Context, node: &str, attachments: &[String], to: Option<&str>) -> Result<AttachmentsCopied> {
    let to = need_to(to)?;
    let (tree, ix) = open(cx, node)?;
    let (to, copied) = files::copy_attachments(tree.node(ix), attachments, to)?;
    Ok(AttachmentsCopied { node: tree.node(ix).path.clone(), to, copied })
}

pub fn file_rename(cx: &Context, node: &str, path: &str, new_name: &str) -> Result<FileRenamed> {
    let (mut tree, ix) = open(cx, node)?;
    let (from, to, file) = files::rename_file(&cx.cx(), &mut tree.all[ix], path, new_name)?;
    Ok(FileRenamed { node: tree.all[ix].path.clone(), from, to, file })
}

/// Moves files or folders of the node to the trash; without `confirmed` it says how many and moves nothing.
pub fn file_remove(cx: &Context, node: &str, paths: &[String], confirmed: bool) -> Result<FilesRemoved> {
    let (mut tree, ix) = open(cx, node)?;
    if !confirmed {
        return Err(Error::usage(format!(
            "This moves {} file(s) or folder(s) of \"{}\" to the trash. Repeat with --confirm.",
            paths.len(),
            tree.all[ix].path
        )));
    }
    let home = trash_home(&tree, ix);
    let removed = files::remove_files(&cx.cx(), &mut tree.all[ix], paths, &home)?;
    Ok(FilesRemoved { node: tree.all[ix].path.clone(), removed })
}

/// Writes a file into a working folder of the node. `content` is asked for after the node is found.
pub fn work_write(cx: &Context, node: &str, task: &str, name: &str, content: impl FnOnce() -> Result<Vec<u8>>, overwrite: bool) -> Result<WorkWritten> {
    let (tree, ix) = open(cx, node)?;
    work::write_work(tree.node(ix), task, name, &content()?, overwrite)
}

pub fn work_list(cx: &Context, node: &str) -> Result<Vec<WorkTask>> {
    let (tree, ix) = open(cx, node)?;
    work::list_work(tree.node(ix))
}

pub fn work_clear(cx: &Context, node: &str, task: &str) -> Result<WorkCleared> {
    let (tree, ix) = open(cx, node)?;
    work::clear_work(&cx.cx(), tree.node(ix), task, &trash_home(&tree, ix))
}

/// The zone of the user's clock: a ZIP file keeps its times on that clock.
fn zone(cx: &Context) -> jiff::tz::TimeZone {
    cx.clock.local(cx.clock.now()).time_zone().clone()
}

/// Packs files and folders of the node into a new ZIP file of the node; nothing is replaced.
pub fn file_zip(cx: &Context, node: &str, paths: &[String], to: Option<&str>) -> Result<Zipped> {
    let to = to.ok_or_else(|| Error::usage("--to is required: the ZIP file to make, by its path from the node's folder."))?;
    let (tree, ix) = open(cx, node)?;
    archives::zip_files(tree.node(ix), paths, to, &zone(cx))
}

/// What a ZIP file of the node holds, without unpacking it.
pub fn file_unzip_list(cx: &Context, node: &str, path: &str) -> Result<ArchiveListing> {
    let (tree, ix) = open(cx, node)?;
    archives::list_archive(tree.node(ix), path, &zone(cx))
}

/// Unpacks a ZIP file of the node into a folder of it; nothing that is there is replaced.
pub fn file_unzip(cx: &Context, node: &str, path: &str, to: Option<&str>) -> Result<Unzipped> {
    let (tree, ix) = open(cx, node)?;
    archives::unzip_file(tree.node(ix), path, to, &zone(cx))
}

/// A part of the text of a file under the node. `limit` not given is a page (40,000 units).
pub fn file_show(cx: &Context, node: &str, path: &str, offset: u64, limit: Option<u64>) -> Result<FileShown> {
    let (tree, ix) = open(cx, node)?;
    content::show_file(tree.node(ix), path, offset, limit.unwrap_or(content::PAGE_CHARS))
}

/// Fails as every command does when the node is not found; for a command line that must say so before it
/// refuses the command's own options.
pub fn node_must_exist(cx: &Context, node: &str) -> Result<()> {
    open(cx, node).map(|_| ())
}

/// LibreOffice's command: a setting without a default.
pub(crate) fn soffice(cx: &Context) -> Result<String> {
    cx.config.need(&crate::brand::env("SOFFICE_COMMAND"), "LibreOffice's soffice, e.g. /opt/homebrew/bin/soffice")
}

/// A PDF of a Word or PowerPoint file of the tree, made by LibreOffice and kept in the tool's folder.
pub fn file_render(cx: &Context, file: &str) -> Result<serde_json::Value> {
    let soffice = soffice(cx)?;
    let tree = load_tree(&cx.config.root()?)?;
    Ok(crate::render::render_pdf(cx.renderer, &soffice, &cx.config.tool_dir, &tree.all, &crate::paths::resolve(file))?.json())
}

/// Pictures of pages of a PDF, a PowerPoint or a Word file of a node; with `save` among its documents, with
/// `work` in a working folder of a task.
pub fn file_pictures(cx: &Context, node: &str, path: &str, pages: Option<&str>, save: bool, work: Option<&str>, overwrite: bool) -> Result<serde_json::Value> {
    let (mut tree, ix) = open(cx, node)?;
    if work.is_some() && save {
        return Err(Error::usage("--save and --work: one or the other"));
    }
    let soffice = || soffice(cx);
    let pages = crate::page_pictures::page_list(pages, "--pages")?;
    let studio = crate::page_pictures::Studio { pdf: cx.pdf, renderer: cx.renderer, soffice: &soffice, tool_dir: &cx.config.tool_dir, nodes: &tree.all };
    let made = crate::page_pictures::page_pictures(&studio, tree.node(ix), path, &pages, save, overwrite, work)?;
    if save {
        save_node(&cx.cx(), &mut tree.all[ix])?;
    }
    Ok(made)
}
