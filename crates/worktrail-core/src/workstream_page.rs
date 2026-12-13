//! Port of src/workstreamPage.ts: the page of a node's workstreams (`workstream page`): one HTML file that draws
//! the workstreams as rows over time, the versions as cards and what each was made from as lines. Written in the
//! tool's folder (`workstreams/<node id>/index.html`, the covers beside it), never in the node. It asks the
//! network for nothing; the app shows it in its own view, which answers the page's requests after checking each
//! against what this command listed. Hidden workstreams and versions are in the page's data, flagged.
//!
//! The page's style, body and script are upstream's own, taken from the page upstream writes
//! (test_scripts/extract-page-templates.mjs), never typed again.

use crate::errors::{Error, Result};
use crate::lineage::Version;
use crate::page_pictures::Studio;
use crate::paths::{exists, extname, join, join_all};
use crate::ports::{Pdf, ToolFailure};
use crate::render::render_pdf;
use crate::settings::{private_dir, private_file};
use crate::store::TreeNode;
use crate::workstreams::Workstreams;
use serde_json::{Value, json};
use worktrail_contract::Object;

const CSS: &str = include_str!("pages/workstreams.css");
const BODY: &str = include_str!("pages/workstreams.body.html");
const SCRIPT: &str = include_str!("pages/workstreams.js");

/// The strings of a list, each once, in the order they are met.
fn once(all: impl Iterator<Item = String>) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for item in all {
        if !out.contains(&item) {
            out.push(item);
        }
    }
    out
}

pub fn workstream_page(pdf: &dyn Pdf, tool_dir: &str, node: &TreeNode, found: &Workstreams, text: &[(String, Vec<String>)]) -> Result<Value> {
    let dir = join_all(tool_dir, &["workstreams", node.data.id()]);
    private_dir(&join(&dir, "covers"))?;
    // A cover is the first page of the version's PDF; it is drawn once.
    let mut todo: Vec<String> = Vec::new();
    let mut covers: Vec<(&str, String)> = Vec::new();
    for v in &found.versions {
        let Some(pdf) = v.sightings.iter().find(|s| s.name.to_lowercase().ends_with(".pdf") && exists(&s.file)) else { continue };
        let cover = format!("covers/{}.jpg", v.id);
        let file = join_all(&dir, &["covers", &format!("{}.jpg", v.id)]);
        if !exists(&file) {
            todo.extend([pdf.file.clone(), "1".to_string(), file]);
        }
        covers.push((&v.id, cover));
    }
    for batch in todo.chunks(60) {
        // A page without covers is still the page.
        let _ = pdf.covers(640, batch);
    }
    let Value::Object(mut data) = found.json() else { return Err(Error::internal("the workstreams are not an object")) };
    let versions: Vec<Value> = found
        .versions
        .iter()
        .map(|v| {
            let Value::Object(mut row) = v.json() else { return Value::Null };
            let cover = covers.iter().find(|(id, _)| *id == v.id).map(|(_, cover)| cover).filter(|cover| exists(&join(&dir, cover)));
            row.insert("cover".into(), json!(cover));
            Value::Object(row)
        })
        .collect();
    data.insert("versions".into(), Value::Array(versions));
    let mut texts = Object::new();
    for (id, pages) in text {
        texts.insert(id.clone(), json!(pages));
    }
    data.insert("text".into(), Value::Object(crate::json::js_order(texts)));
    data.insert("title".into(), json!(node.data.title()));
    let written = serde_json::to_string(&Value::Object(data)).map_err(|e| Error::internal(e.to_string()))?.replace('<', "\\u003c");
    let html = format!(
        "<!doctype html>\n<html lang=\"en\"><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width,initial-scale=1\">\n<title>Workstreams</title>\n<style>{CSS}</style></head><body>\n{BODY}\n<script type=\"application/json\" id=\"data\">{written}</script>\n<script>{SCRIPT}</script></body></html>\n"
    );
    let file = join(&dir, "index.html");
    private_file(&file, html.as_bytes())?;
    Ok(json!({
        "node": node.path,
        "file": file,
        "saved": found.saved,
        "streams": found.streams.len(),
        "named": found.streams.iter().filter(|s| s.named).count(),
        "versions": found.versions.len(),
        // What the page may ask to hide or show again: the ids it was written with.
        "streamIds": found.streams.iter().map(|s| &s.id).collect::<Vec<_>>(),
        "versionIds": found.versions.iter().map(|v| &v.id).collect::<Vec<_>>(),
        "files": once(found.versions.iter().flat_map(|v| v.sightings.iter().map(|s| s.file.clone()))),
        "emails": once(found.versions.iter().flat_map(|v| v.sightings.iter().filter_map(|s| s.email.clone()))),
    }))
}

/// Pictures of pages of one version (`workstream pictures`), for the page of workstreams to show a page as it
/// looks: from the version's PDF, else from its PowerPoint file made a PDF first (LibreOffice). Kept beside the
/// page (`workstreams/<node id>/pages/`), drawn once.
pub fn version_pictures(studio: &Studio, node: &TreeNode, version: &Version, pages: &[usize]) -> Result<Value> {
    if pages.is_empty() {
        return Err(Error::usage("workstream pictures: say which pages with --pages (1,4,9-12)."));
    }
    let dir = join_all(studio.tool_dir, &["workstreams", node.data.id(), "pages"]);
    private_dir(&dir)?;
    let here = |ext: &str| version.sightings.iter().rev().find(|s| extname(&s.name).to_lowercase() == ext && exists(&s.file)).map(|s| s.file.clone());
    let pdf = match here(".pdf") {
        Some(pdf) => pdf,
        None => {
            let Some(deck) = here(".pptx") else {
                return Err(Error::usage(format!("\"{}\" has no pages to picture: only a PDF or a PowerPoint file has.", version.name)));
            };
            render_pdf(studio.renderer, &(studio.soffice)()?, studio.tool_dir, studio.nodes, &deck)?.pdf
        }
    };
    let file = |n: usize| join(&dir, &format!("{}-{n:03}.jpg", version.id));
    let todo: Vec<String> = pages.iter().filter(|n| !exists(&file(**n))).flat_map(|n| [pdf.clone(), n.to_string(), file(*n)]).collect();
    if !todo.is_empty()
        && let Err(failure) = studio.pdf.covers(1500, &todo) {
            let said = match failure {
                ToolFailure::NotFound => "spawn /usr/bin/osascript ENOENT".to_string(),
                ToolFailure::TimedOut => "it took more than 5 minutes".to_string(),
                ToolFailure::Failed(said) => said,
            };
            return Err(Error::new("render", format!("No picture of \"{}\" could be made: {said}", version.name)));
        }
    Ok(json!({
        "node": node.path, "version": version.id, "name": version.name,
        "pictures": pages.iter().map(|n| json!({ "page": n, "file": Some(file(*n)).filter(|f| exists(f)) })).collect::<Vec<_>>(),
    }))
}
