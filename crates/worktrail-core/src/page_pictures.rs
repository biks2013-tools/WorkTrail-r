//! Pictures (PNG, 1600 pixels wide) of pages of a PDF, or of the slides and pages of a PowerPoint or Word file of
//! a node (made a PDF first by `render_pdf`, which needs LibreOffice). Kept in the tool's folder
//! (`page-pictures/`, one set per version of the file); with `save`, also put among the node's documents as new
//! PNG documents. Port of src/pagePictures.ts; the drawing itself is the `Pdf` port's.

use crate::annotations::item_key;
use crate::documents::{put_document, read_documents};
use crate::errors::{Error, Result};
use crate::paths::{basename, exists, extname, is_dir, join};
use crate::ports::{Pdf, Renderer, ToolFailure};
use crate::render::{PAGED, private_dir, render_pdf, version_id};
use crate::store::TreeNode;
use crate::text::{js_re, js_trim, norm};
use crate::work::{work_folder, write_work};
use serde_json::{Map, Value, json};

/// How wide a page is drawn, in pixels: a slide comes out 1600 × 900, sharp enough to read its small print.
const WIDTH: u32 = 1600;

/// The page numbers in "1,4,9-12" (from 1).
pub fn page_list(given: Option<&str>, option: &str) -> Result<Vec<usize>> {
    let Some(given) = given else { return Ok(Vec::new()) };
    let refuse = || Error::usage(format!("{option} is a list of numbers from 1, with commas and ranges: 1,4,9-12"));
    let mut pages: Vec<usize> = Vec::new();
    for part in given.split(',').map(js_trim) {
        let m = js_re!(r"^([0-9]+)(?:-([0-9]+))?$").captures(part).ok_or_else(refuse)?;
        let from: usize = m[1].parse().map_err(|_| refuse())?;
        let to: usize = match m.get(2) {
            Some(to) => to.as_str().parse().map_err(|_| refuse())?,
            None => from,
        };
        if from < 1 || to < from || to - from > 500 {
            return Err(refuse());
        }
        for n in from..=to {
            if !pages.contains(&n) {
                pages.push(n);
            }
        }
    }
    Ok(pages)
}

/// What a picture of page `n` of `file` is called among the node's documents: "Roadmap - slide 04.png".
fn saved_name(file: &str, unit: &str, n: usize, total: usize) -> String {
    let name = basename(file);
    let stem = &name[..name.len() - extname(name).len()];
    format!("{stem} - {unit} {n:0width$}.png", width = total.to_string().len().max(2))
}

/// Refuses before anything is written when a name is taken (and not to be replaced), so a set is saved whole or
/// not at all.
fn names_free(node: &TreeNode, names: &[String], overwrite: bool) -> Result<()> {
    let documents = read_documents(node)?;
    let taken: Vec<_> = documents.iter().filter(|d| names.iter().any(|n| norm(n) == norm(&d.name)) && (!overwrite || d.location != "documents")).collect();
    if taken.is_empty() {
        return Ok(());
    }
    let listed = taken.iter().map(|d| format!("\"{}\"", d.name)).collect::<Vec<_>>().join(", ");
    let advice = if taken.iter().all(|d| d.location == "documents") { " Use --overwrite to replace them." } else { " A file of the folder or an attachment is never replaced." };
    Err(Error::conflict(format!("\"{}\" already has {listed}.{advice}", node.path)))
}

/// The same for a task's working folder.
fn work_names_free(node: &TreeNode, task: &str, names: &[String], overwrite: bool) -> Result<()> {
    if overwrite {
        return Ok(());
    }
    let folder = work_folder(node, task)?;
    let taken: Vec<&String> = names.iter().filter(|n| exists(&join(&folder, n))).collect();
    if taken.is_empty() {
        return Ok(());
    }
    Err(Error::conflict(format!("The working folder \"_work/{task}\" already has {}. Use --overwrite to replace them.", taken.iter().map(|n| format!("\"{n}\"")).collect::<Vec<_>>().join(", "))))
}

/// Puts pictures made elsewhere (a deck's slides: their numbers and files) among the node's documents, or with
/// `work` in a working folder of a task: "Deck - slide 04.png". What each was saved as.
pub fn save_pictures(node: &TreeNode, from: &str, shots: &[(usize, String)], total: usize, overwrite: bool, work: Option<&str>) -> Result<Vec<String>> {
    let names: Vec<String> = shots.iter().map(|(slide, _)| saved_name(from, "slide", *slide, total)).collect();
    if let Some(task) = work {
        work_names_free(node, task, &names, overwrite)?;
        return shots.iter().zip(&names).map(|((_, file), name)| Ok(write_work(node, task, name, &std::fs::read(file)?, overwrite)?.file.path)).collect();
    }
    names_free(node, &names, overwrite)?;
    shots.iter().zip(&names).map(|((_, file), name)| Ok(put_document(node, name, &std::fs::read(file)?, overwrite, None)?.document.name)).collect()
}

/// What draws and where the drawings are kept.
pub struct Studio<'a> {
    pub pdf: &'a dyn Pdf,
    pub renderer: &'a dyn Renderer,
    /// LibreOffice's command: asked only when a file is not a PDF.
    pub soffice: &'a dyn Fn() -> Result<String>,
    pub tool_dir: &'a str,
    pub nodes: &'a [TreeNode],
}

#[allow(clippy::too_many_arguments)]
pub fn page_pictures(studio: &Studio, node: &TreeNode, path: &str, pages: &[usize], save: bool, overwrite: bool, work: Option<&str>) -> Result<Value> {
    let key = item_key(node, path)?;
    let file = join(&node.dir, &key);
    if !exists(&file) {
        return Err(Error::not_found(format!("\"{}\" has nothing at \"{key}\".", node.path)));
    }
    if is_dir(&file) {
        return Err(Error::usage(format!("\"{key}\" is a folder, not a document.")));
    }
    let ext = extname(&file).to_lowercase();
    if ext != ".pdf" && !PAGED.contains(&ext.as_str()) {
        return Err(Error::usage(format!("\"{}\" has no pages to picture: only PDF, {}.", basename(&file), PAGED.join(", "))));
    }
    let (pdf, unit) = if ext == ".pdf" {
        (file.clone(), "page")
    } else {
        let rendered = render_pdf(studio.renderer, &(studio.soffice)()?, studio.tool_dir, studio.nodes, &file)?;
        (rendered.pdf, rendered.unit)
    };
    let dir = join(&join(studio.tool_dir, "page-pictures"), &version_id(&pdf)?);
    private_dir(&dir)?;
    let draw = |wanted: &[usize]| -> Result<usize> {
        match studio.pdf.draw(&pdf, &dir, wanted, WIDTH) {
            Ok(count) => Ok(count),
            Err(ToolFailure::NotFound) => Err(Error::new("render", "Pictures of pages are made with macOS's osascript, which is not on this machine.")),
            Err(ToolFailure::TimedOut) => Err(Error::new("render", format!("No picture of \"{}\" could be made: it took more than 5 minutes", basename(&file)))),
            Err(ToolFailure::Failed(said)) => Err(Error::new("render", format!("No picture of \"{}\" could be made: {said}", basename(&file)))),
        }
    };
    // The number of pages first (drawing page 1 tells it), then only the pictures not made before.
    let count = draw(&[1])?;
    let wanted: Vec<usize> = if pages.is_empty() { (1..=count).collect() } else { pages.to_vec() };
    let missing: Vec<String> = wanted.iter().filter(|n| **n > count).map(usize::to_string).collect();
    if !missing.is_empty() {
        return Err(Error::usage(format!("\"{}\" has {count} {unit}(s); there is no {}.", basename(&file), missing.join(", "))));
    }
    let picture = |n: usize| join(&dir, &format!("page-{n:03}.png"));
    let todo: Vec<usize> = wanted.iter().copied().filter(|n| !exists(&picture(*n))).collect();
    if !todo.is_empty() {
        draw(&todo)?;
    }
    if let Some(missed) = wanted.iter().find(|n| !exists(&picture(**n))) {
        return Err(Error::new("render", format!("The picture of {unit} {missed} of \"{}\" was not made.", basename(&file))));
    }
    let names: Vec<String> = wanted.iter().map(|n| saved_name(&file, unit, *n, count)).collect();
    if let Some(task) = work {
        work_names_free(node, task, &names, overwrite)?;
    } else if save {
        names_free(node, &names, overwrite)?;
    }
    let mut rows = Vec::new();
    for (n, name) in wanted.iter().zip(&names) {
        let mut row = Map::new();
        row.insert(unit.to_string(), json!(n));
        row.insert("file".to_string(), json!(picture(*n)));
        if let Some(task) = work {
            row.insert("saved".to_string(), json!(write_work(node, task, name, &std::fs::read(picture(*n))?, overwrite)?.file.path));
        } else if save {
            row.insert("saved".to_string(), json!(put_document(node, name, &std::fs::read(picture(*n))?, overwrite, None)?.document.name));
        }
        rows.push(Value::Object(row));
    }
    Ok(json!({ "node": node.path, "path": key, "unit": unit, "count": count, "pictures": rows }))
}
