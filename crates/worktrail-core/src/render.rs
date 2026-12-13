//! A PDF of an Office document, made with LibreOffice (the `Renderer` port) so that an app can show it page by
//! page. Kept in `<tool folder>/renditions/`, named by the file's path, size and time, so a changed file is made
//! again; nothing is written next to the file. Port of src/render.ts.

use crate::brand;
use crate::errors::{Error, Result};
use crate::hash::sha256_hex;
use crate::paths::{SEP, basename, exists, extname, join};
use crate::ports::{Renderer, ToolFailure};
use crate::store::TreeNode;
use serde_json::{Value, json};

/// The Office files shown as pages: word processing and presentations.
pub const PAGED: [&str; 9] = [".docx", ".doc", ".odt", ".rtf", ".pptx", ".ppt", ".odp", ".key", ".pages"];
const SLIDES: [&str; 4] = [".pptx", ".ppt", ".odp", ".key"];

pub struct Rendered {
    pub file: String,
    pub pdf: String,
    pub unit: &'static str,
    pub cached: bool,
}

impl Rendered {
    pub fn json(&self) -> Value {
        json!({ "file": self.file, "pdf": self.pdf, "unit": self.unit, "cached": self.cached })
    }
}

/// A folder only the user reads, with the ones above it that are missing.
pub fn private_dir(dir: &str) -> Result<()> {
    let mut builder = std::fs::DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        builder.mode(0o700);
    }
    Ok(builder.create(dir)?)
}

/// A name for the file as it is now: its path, size and time. Upstream takes the first 20 hex digits of a SHA-1
/// of the same three; this is of a SHA-256 (the caches of the two programs are apart anyway).
pub fn version_id(file: &str) -> Result<String> {
    let info = std::fs::metadata(file)?;
    let changed = info.modified()?.duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos());
    Ok(sha256_hex(format!("{file}\0{}\0{changed}", info.len()).as_bytes())[..20].to_string())
}

pub fn render_pdf(renderer: &dyn Renderer, soffice: &str, tool_dir: &str, nodes: &[TreeNode], file: &str) -> Result<Rendered> {
    let ext = extname(file).to_lowercase();
    if !PAGED.contains(&ext.as_str()) {
        return Err(Error::usage(format!("\"{}\" is not a document shown as pages ({}).", basename(file), PAGED.join(", "))));
    }
    if !exists(file) {
        return Err(Error::not_found(format!("No such file: {file}")));
    }
    if !nodes.iter().any(|n| file.starts_with(&format!("{}{SEP}", n.dir))) {
        return Err(Error::usage(format!("\"{file}\" is not a file of the tree.")));
    }
    let id = version_id(file)?;
    let dir = join(tool_dir, "renditions");
    let pdf = join(&dir, &format!("{id}.pdf"));
    let unit = if SLIDES.contains(&ext.as_str()) { "slide" } else { "page" };
    if exists(&pdf) {
        return Ok(Rendered { file: file.to_string(), pdf, unit, cached: true });
    }
    let work = join(&dir, &format!("work-{id}-{}", std::process::id()));
    private_dir(&work)?;
    let made = (|| {
        // Its own profile, so that a LibreOffice the user has open does not take the job or lock it.
        match renderer.to_pdf(soffice, &join(&dir, "profile"), &work, file) {
            Ok(()) => {}
            Err(ToolFailure::NotFound) => return Err(Error::new("render", format!("LibreOffice not found: {soffice} ({}).", brand::env("SOFFICE_COMMAND")))),
            Err(ToolFailure::TimedOut) => return Err(Error::new("render", format!("LibreOffice could not make a PDF of \"{}\": it took more than 3 minutes", basename(file)))),
            Err(ToolFailure::Failed(said)) => return Err(Error::new("render", format!("LibreOffice could not make a PDF of \"{}\": {said}", basename(file)))),
        }
        let mut names: Vec<String> = std::fs::read_dir(&work)?.filter_map(|entry| entry.ok()).map(|entry| entry.file_name().to_string_lossy().into_owned()).collect();
        names.sort();
        let Some(made) = names.iter().find(|name| name.to_lowercase().ends_with(".pdf")) else { return Err(Error::new("render", format!("LibreOffice made no PDF of \"{}\".", basename(file)))) };
        std::fs::rename(join(&work, made), &pdf).map_err(|error| Error::new("render", format!("LibreOffice could not make a PDF of \"{}\": {error}", basename(file))))?;
        Ok(())
    })();
    let _ = std::fs::remove_dir_all(&work);
    made?;
    Ok(Rendered { file: file.to_string(), pdf, unit, cached: false })
}
