//! The text of a file page by page: the pages of a PDF (the `Pdf` port), the slides of a PowerPoint file, the
//! sheets of an Excel file, a Word file as one page. None for a file that cannot be read (a picture, a protected
//! message, an old format). Kept in `<tool folder>/page-text/`, named by the file's path, size and time; nothing
//! is written next to the file. Port of src/pageText.ts.

use crate::errors::Result;
use crate::json::write_json;
use crate::paths::{exists, extname, join};
use crate::ports::Pdf;
use crate::render::{private_dir, version_id};
use std::collections::HashMap;
use worktrail_office::ooxml_read::{read_docx, read_pptx, read_xlsx};
use worktrail_office::zip::ZipArchive;

/// How many PDFs are read at once: starting the reader costs more than reading a file.
const BATCH: usize = 24;

pub type Pages = Option<Vec<String>>;

fn office(file: &str, ext: &str) -> Pages {
    let zip = ZipArchive::new(std::fs::read(file).ok()?).ok()?;
    match ext {
        ".pptx" => Some(read_pptx(&zip).ok()?.into_iter().map(|s| s.text).collect()),
        ".docx" => Some(vec![read_docx(&zip).ok()?]),
        _ => Some(read_xlsx(&zip, 400).ok()?.into_iter().map(|s| format!("{}\n{}", s.name, s.text)).collect()),
    }
}

/// Where the text of a file's pages is kept once it was read: for what reads a file once and must leave nothing.
pub fn page_text_cache(tool_dir: &str, file: &str) -> Result<String> {
    Ok(join(&join(tool_dir, "page-text"), &format!("{}.json", version_id(file)?)))
}

pub fn page_texts(pdf: &dyn Pdf, tool_dir: &str, files: &[String]) -> Result<HashMap<String, Pages>> {
    let dir = join(tool_dir, "page-text");
    private_dir(&dir)?;
    let mut texts: HashMap<String, Pages> = HashMap::new();
    let mut cache_of: HashMap<String, String> = HashMap::new();
    let mut pdfs: Vec<String> = Vec::new();
    for file in files {
        if texts.contains_key(file) || cache_of.contains_key(file) {
            continue;
        }
        let ext = extname(file).to_lowercase();
        if !exists(file) || ![".pdf", ".pptx", ".docx", ".xlsx"].contains(&ext.as_str()) {
            texts.insert(file.clone(), None);
            continue;
        }
        let cache = join(&dir, &format!("{}.json", version_id(file)?));
        if exists(&cache) {
            let kept: Pages = serde_json::from_str(&String::from_utf8_lossy(&std::fs::read(&cache)?)).map_err(|error| crate::errors::Error::internal(format!("{cache}: {error}")))?;
            texts.insert(file.clone(), kept);
            continue;
        }
        if ext == ".pdf" {
            cache_of.insert(file.clone(), cache);
            pdfs.push(file.clone());
        } else {
            let read = office(file, &ext);
            write_json(&cache, &read)?;
            texts.insert(file.clone(), read);
        }
    }
    for (i, batch) in pdfs.chunks(BATCH).enumerate() {
        let out = join(&dir, &format!("batch-{}-{}.json", std::process::id(), i * BATCH));
        let read = pdf.texts(batch, &out).filter(|read| read.len() >= batch.len());
        let _ = std::fs::remove_file(&out);
        // One unreadable batch does not stop the rest: its files count as not read, and are tried again next time.
        let Some(read) = read else {
            for file in batch {
                texts.insert(file.clone(), None);
            }
            continue;
        };
        for (file, pages) in batch.iter().zip(read) {
            write_json(&cache_of[file], &pages)?;
            texts.insert(file.clone(), pages);
        }
    }
    Ok(texts)
}
