//! Port of src/content.ts — what a file under a node says, as text, in parts: text files as they are, Word,
//! Excel and PowerPoint read out (`worktrail_office::ooxml_read`). PDF is not read here, as upstream.

use crate::annotations::item_key;
use crate::brand::EXECUTABLE;
use crate::errors::{Error, Result};
use crate::paths::{exists, extname, is_dir, join_tidy};
use crate::store::TreeNode;
use worktrail_contract::FileShown;

/// How much text one answer carries when no --limit is given; the rest is read on with --offset.
pub const PAGE_CHARS: u64 = 40_000;
/// Rows read of each sheet of a workbook.
const MAX_SHEET_ROWS: usize = 500;

const TEXT: [&str; 16] = [".md", ".markdown", ".txt", ".csv", ".tsv", ".json", ".jsonl", ".yaml", ".yml", ".html", ".htm", ".xml", ".log", ".eml", ".ics", ".vcf"];
const OFFICE: [&str; 3] = [".docx", ".xlsx", ".pptx"];

/// `path` is from the node's folder (as the lists give it) or absolute inside it. `offset` and `limit` count
/// UTF-16 units, as upstream's do.
pub fn show_file(node: &TreeNode, path: &str, offset: u64, limit: u64) -> Result<FileShown> {
    let key = item_key(node, path)?;
    let file = join_tidy(&node.dir, &key);
    if !exists(&file) {
        return Err(Error::not_found(format!("\"{}\" has nothing at \"{key}\".", node.path)));
    }
    if is_dir(&file) {
        return Err(Error::usage(format!("\"{key}\" is a folder. Its files: {EXECUTABLE} file list")));
    }
    let extension = extname(&file).to_lowercase();
    let office = OFFICE.contains(&extension.as_str());
    if !office && !TEXT.contains(&extension.as_str()) {
        let why = if extension == ".pdf" {
            "PDF files are not read by the CLI yet".to_string()
        } else {
            format!("files of type \"{}\" cannot be read as text", if extension.is_empty() { "unknown" } else { &extension })
        };
        return Err(Error::new("unreadable", format!("{why}: {file}")));
    }
    let bytes = std::fs::read(&file)?;
    let text = if office { worktrail_office::ooxml_read::read_office(bytes, &extension, MAX_SHEET_ROWS).map_err(Error::internal)? } else { String::from_utf8_lossy(&bytes).into_owned() };
    let units: Vec<u16> = text.encode_utf16().collect();
    let length = units.len() as u64;
    let end = length.min(offset.saturating_add(limit));
    let start = offset.min(end);
    Ok(FileShown {
        node: node.path.clone(),
        path: key,
        file,
        kind: if office { extension[1..].to_string() } else { "text".to_string() },
        characters: length,
        offset,
        text: String::from_utf16_lossy(&units[start as usize..end as usize]),
        next: if end < length { Some(end) } else { None },
    })
}
