//! Port of app/Sources/WorktreeKit/Clipboard.swift
//!
//! The clipboard itself (AppKit's `NSPasteboard`) is the caller's: it reads what the clipboard holds into a
//! [`ClipboardHolds`] (a picture held only as TIFF is converted to PNG by the caller), and gives the moment, the
//! time zone and the folder to write into.

use std::path::{Path, PathBuf};

use jiff::Timestamp;
use jiff::tz::TimeZone;
use unicode_segmentation::UnicodeSegmentation;

/// What the clipboard holds that can be pasted into a node's files or documents (P-234): files copied in the
/// Finder, a picture, or text. Files come first (a copied file also carries its name as text and its icon as a
/// picture), then a picture (a copied picture of a web page also carries text), then text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ClipboardContent {
    Files(Vec<PathBuf>),
    /// PNG data.
    Image(Vec<u8>),
    Text(String),
}

/// The last component of a path, as `URL.lastPathComponent`.
fn last_path_component(path: &Path) -> String {
    match path.file_name() {
        Some(name) => name.to_string_lossy().into_owned(),
        None => path.to_string_lossy().into_owned(),
    }
}

impl ClipboardContent {
    /// In words, for a button's help and for a message.
    pub fn described(&self) -> String {
        match self {
            ClipboardContent::Files(paths) => {
                if paths.len() == 1 {
                    format!("the file “{}”", last_path_component(&paths[0]))
                } else {
                    format!("{} files", paths.len())
                }
            }
            ClipboardContent::Image(_) => "a picture".to_string(),
            ClipboardContent::Text(text) => format!("text ({} characters)", text.graphemes(true).count()),
        }
    }
}

/// What the clipboard holds, read by the caller: the file URLs copied (file URLs only), the PNG data (or the
/// TIFF data converted to PNG), and the plain text.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ClipboardHolds {
    pub files: Vec<PathBuf>,
    pub png: Option<Vec<u8>>,
    pub text: Option<String>,
}

/// `Clipboard.content(of:)`: the copied files that are still there, else a picture that is not empty, else text
/// that is not only white space and line breaks (Foundation's `whitespacesAndNewlines`: Unicode's White_Space
/// and U+200B); `None` when there is nothing to paste.
pub fn content(holds: &ClipboardHolds) -> Option<ClipboardContent> {
    let files: Vec<PathBuf> = holds.files.iter().filter(|path| path.exists()).cloned().collect();
    if !files.is_empty() {
        return Some(ClipboardContent::Files(files));
    }
    if let Some(png) = &holds.png
        && !png.is_empty()
    {
        return Some(ClipboardContent::Image(png.clone()));
    }
    if let Some(text) = &holds.text
        && !text.trim_matches(|c: char| c.is_whitespace() || c == '\u{200B}').is_empty()
    {
        return Some(ClipboardContent::Text(text.clone()));
    }
    None
}

/// The name a pasted picture or text gets: "Pasted image 2026-12-11 11.15.03.png". No ":" in it, which a file
/// name of the tree cannot have.
pub fn name(content: &ClipboardContent, at: Timestamp, time_zone: &TimeZone) -> Option<String> {
    // DateFormatter "yyyy-MM-dd HH.mm.ss" with the en_US_POSIX locale.
    let stamp = at.to_zoned_datetime(time_zone.clone()).strftime("%Y-%m-%d %H.%M.%S").to_string();
    match content {
        ClipboardContent::Files(_) => None,
        ClipboardContent::Image(_) => Some(format!("Pasted image {stamp}.png")),
        ClipboardContent::Text(_) => Some(format!("Pasted text {stamp}.txt")),
    }
}

/// The files of a paste: the copied files themselves, or the picture or the text written into a new temporary
/// folder.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PasteFiles {
    pub paths: Vec<PathBuf>,
    /// The folder written, which the caller removes when the copy is made; `None` for copied files.
    pub temporary: Option<PathBuf>,
}

/// The content as files to copy: the copied files themselves, or the picture or the text written into `folder`
/// (made when missing), a new temporary folder the caller chose and removes when the copy is made. The Swift
/// makes it itself as "worktree-paste-<UUID>" in the system's temporary folder.
pub fn files(content: &ClipboardContent, at: Timestamp, time_zone: &TimeZone, folder: &Path) -> std::io::Result<PasteFiles> {
    if let ClipboardContent::Files(paths) = content {
        return Ok(PasteFiles { paths: paths.clone(), temporary: None });
    }
    std::fs::create_dir_all(folder)?;
    let file = folder.join(name(content, at, time_zone).unwrap_or_else(|| "Pasted".to_string()));
    match content {
        ClipboardContent::Image(png) => std::fs::write(&file, png)?,
        ClipboardContent::Text(text) => std::fs::write(&file, text.as_bytes())?,
        ClipboardContent::Files(_) => {}
    }
    Ok(PasteFiles { paths: vec![file], temporary: Some(folder.to_path_buf()) })
}
