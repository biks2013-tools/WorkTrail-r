//! Port of app/Sources/WorktreeKit/Models.swift (the files and folders under a node, and their marks)

use serde::Deserialize;

use crate::text;

/// What a file or a folder of a node can be marked as (`file mark --as`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum FileRole {
    Document,
    Meeting,
    Email,
    Attachment,
}

impl FileRole {
    /// Every role, in the Swift's order (`CaseIterable`).
    pub const ALL: [FileRole; 4] = [FileRole::Document, FileRole::Meeting, FileRole::Email, FileRole::Attachment];

    /// The raw value: "document", "meeting", "email", "attachment".
    pub fn id(&self) -> &'static str {
        match self {
            FileRole::Document => "document",
            FileRole::Meeting => "meeting",
            FileRole::Email => "email",
            FileRole::Attachment => "attachment",
        }
    }

    pub fn label(&self) -> &'static str {
        match self {
            FileRole::Document => "Document",
            FileRole::Meeting => "Meeting",
            FileRole::Email => "Email",
            FileRole::Attachment => "Attachment",
        }
    }

    /// The SF Symbol the app draws it with.
    pub fn symbol(&self) -> &'static str {
        match self {
            FileRole::Document => "doc.text",
            FileRole::Meeting => "waveform",
            FileRole::Email => "envelope",
            FileRole::Attachment => "paperclip",
        }
    }
}

/// A row of `file list`: a file or a folder under a node.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CaseFile {
    pub node: String,
    /// From the node's folder, joined with "/".
    pub path: String,
    pub name: String,
    #[serde(rename = "type")]
    pub r#type: String,
    pub depth: i64,
    pub size: i64,
    pub modified: String,
    /// What it counts as: its own mark or the mark of a folder above it.
    #[serde(default)]
    pub role: Option<FileRole>,
    /// The mark on this very file or folder.
    #[serde(default)]
    pub marked: Option<FileRole>,
    /// Not to be shown: hidden itself (`file hide`) or in a hidden folder.
    #[serde(default)]
    pub hidden: Option<bool>,
    /// Hidden by its own entry.
    #[serde(default)]
    pub hidden_here: Option<bool>,
    /// The user's note on the file or folder.
    #[serde(default)]
    pub note: Option<String>,
    pub text: bool,
    pub file: String,
}

impl CaseFile {
    pub fn is_hidden(&self) -> bool {
        self.hidden == Some(true)
    }

    pub fn id(&self) -> &str {
        &self.file
    }

    pub fn is_folder(&self) -> bool {
        self.r#type == "folder"
    }

    /// The folder it is in, from the node's folder; empty at the top.
    pub fn parent(&self) -> String {
        let parts = text::parts(&self.path, '/');
        parts[..parts.len().saturating_sub(1)].join("/")
    }
}
