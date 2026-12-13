//! Port of app/Sources/WorktreeKit/Models.swift (documents: a node's documents, their folders, their sort, a
//! document's line of versions, what changed in a version, and the sorted list kept between draws)

use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};

use jiff::Timestamp;
use serde::Deserialize;

use crate::format;
use crate::order;
use crate::text;

/// A row of `doc list`
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct SavedDocument {
    pub node: String,
    pub name: String,
    pub size: i64,
    pub modified: String,
    /// For a saved attachment: when its email was sent. The file's own time is only when it was saved.
    #[serde(default)]
    pub sent: Option<String>,
    pub text: bool,
    pub file: String,
    /// "documents": in `_documents`, written by the tool. "folder": a file of the node's own folder.
    pub location: String,
    /// The user's note on the document.
    #[serde(default)]
    pub note: Option<String>,
    /// In the node's History (`doc archive`): shown apart, under "History".
    #[serde(default)]
    pub archived: Option<bool>,
    /// The folder of the node's documents it is in ("Contracts/2026"); None or "" for none. A document kept in
    /// `_documents` is there on disk, a link (a file of the node, an attachment) as data.
    #[serde(default)]
    pub folder: Option<String>,
    #[serde(default)]
    pub version: Option<DocumentVersion>,
}

/// `SavedDocument.Version`: its place in a line of versions the user made (`doc version link`).
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct DocumentVersion {
    /// 1 is the oldest.
    pub number: i64,
    pub of: i64,
    /// The files of the version before and of the one after.
    #[serde(default)]
    pub previous: Option<String>,
    #[serde(default)]
    pub next: Option<String>,
}

impl SavedDocument {
    /// The document's date and time: of its email for an attachment, else when the file last changed.
    pub fn date(&self) -> &str {
        self.sent.as_deref().unwrap_or(&self.modified)
    }

    pub fn is_archived(&self) -> bool {
        self.archived == Some(true)
    }

    pub fn in_folder(&self) -> &str {
        self.folder.as_deref().unwrap_or("")
    }

    /// The whole line of versions this document is in, oldest first; empty when it is in none.
    pub fn line(&self, documents: &[SavedDocument]) -> Vec<SavedDocument> {
        if self.version.is_none() {
            return Vec::new();
        }
        let mut by_file: HashMap<&str, &SavedDocument> = HashMap::new();
        for document in documents {
            by_file.entry(document.file.as_str()).or_insert(document);
        }
        let step = |document: &SavedDocument, back: bool| -> Option<SavedDocument> {
            let version = document.version.as_ref()?;
            let file = if back { version.previous.as_deref() } else { version.next.as_deref() }?;
            by_file.get(file).map(|&found| found.clone())
        };
        let mut first = self.clone();
        // No more steps than there are documents, whatever the data says.
        for _ in documents {
            let Some(before) = step(&first, true) else { break };
            first = before;
        }
        let mut line = vec![first];
        for _ in documents {
            let Some(after) = step(line.last().expect("the line holds its first"), false) else { break };
            line.push(after);
        }
        line
    }

    pub fn id(&self) -> &str {
        &self.file
    }

    pub fn is_own_file(&self) -> bool {
        self.location == "folder"
    }

    /// A saved attachment marked as a document: it stays with its email.
    pub fn is_attachment(&self) -> bool {
        self.location == "attachment"
    }
}

/// A row of `doc folder list`: a folder of a node's documents (a real folder under `_documents`).
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct DocumentFolder {
    pub node: String,
    /// Its path among the node's documents: "Contracts/2026".
    pub path: String,
    pub name: String,
    /// How many documents are directly in it.
    pub documents: i64,
    pub file: String,
}

impl DocumentFolder {
    pub fn id(&self) -> &str {
        &self.path
    }

    /// How deep it is: 0 for a folder at the top (-1 for an empty path, as the Swift counts).
    pub fn depth(&self) -> i64 {
        text::parts(&self.path, '/').len() as i64 - 1
    }

    /// The folder above it, or "" at the top.
    pub fn parent(&self) -> String {
        match self.path.rfind('/') {
            Some(at) => self.path[..at].to_string(),
            None => String::new(),
        }
    }

    /// The folders to show, given the closed ones: one is shown when no folder above it is closed.
    pub fn visible(folders: &[DocumentFolder], closed: &HashSet<String>) -> Vec<DocumentFolder> {
        Self::ordered(folders)
            .into_iter()
            .filter(|folder| !closed.iter().any(|above| folder.path.starts_with(&format!("{above}/"))))
            .collect()
    }

    /// As a tree reads: each folder followed by the ones inside it, names compared level by level, as Finder
    /// compares them (`localizedStandardCompare`), so "Contracts/2026" comes before "Contracts 2", which a comparison
    /// of the whole paths would turn round.
    pub fn ordered(folders: &[DocumentFolder]) -> Vec<DocumentFolder> {
        let standard = order::Standard::new();
        let less = |a: &DocumentFolder, b: &DocumentFolder| {
            let (x, y) = (text::parts(&a.path, '/'), text::parts(&b.path, '/'));
            for (p, q) in x.iter().zip(&y) {
                if p != q {
                    return standard.compare(p, q) == Ordering::Less;
                }
            }
            x.len() < y.len()
        };
        let mut sorted = folders.to_vec();
        sorted.sort_by(|a, b| order::by_less(a, b, less));
        sorted
    }
}

/// How the list of documents is sorted, as the app keeps it ("date:desc").
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DocumentSort {
    pub column: DocumentColumn,
    pub ascending: bool,
}

/// `DocumentSort.Column`
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DocumentColumn {
    Name,
    Date,
}

impl DocumentColumn {
    /// Every column, in the Swift's order (`CaseIterable`).
    pub const ALL: [DocumentColumn; 2] = [DocumentColumn::Name, DocumentColumn::Date];

    pub fn raw_value(&self) -> &'static str {
        match self {
            DocumentColumn::Name => "name",
            DocumentColumn::Date => "date",
        }
    }

    pub fn from_raw_value(raw: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|column| column.raw_value() == raw)
    }
}

impl DocumentSort {
    pub fn new(column: DocumentColumn, ascending: bool) -> Self {
        DocumentSort { column, ascending }
    }

    /// The order the CLI lists them in: by name.
    pub const STANDARD: DocumentSort = DocumentSort { column: DocumentColumn::Name, ascending: true };

    /// "date:desc", as the app keeps it; None for anything else.
    pub fn from_text(text: Option<&str>) -> Option<Self> {
        let parts = text::parts(text?, ':');
        if parts.len() != 2 || !["asc", "desc"].contains(&parts[1]) {
            return None;
        }
        Some(DocumentSort::new(DocumentColumn::from_raw_value(parts[0])?, parts[1] == "asc"))
    }

    pub fn text(&self) -> String {
        format!("{}:{}", self.column.raw_value(), if self.ascending { "asc" } else { "desc" })
    }

    /// Names as Finder sorts them (numbers by value, case ignored); dates by the moment, whatever zone each was
    /// written in (a date that is not an ISO 8601 moment counts as the earliest). Documents of the same date (or
    /// name) keep the order by name (or date) under them, then by file (Swift's `<`).
    pub fn sorted(&self, documents: &[SavedDocument]) -> Vec<SavedDocument> {
        // Each document's date is read once, not at every comparison (BUG-039: reading a date costs far more than
        // comparing two, and a list is compared many times over). None stands for `Date.distantPast`.
        let mut keyed: Vec<(SavedDocument, Option<Timestamp>)> = documents
            .iter()
            .map(|document| (document.clone(), format::internet_date_time(document.date())))
            .collect();
        let standard = order::Standard::new();
        let by_name = |a: &(SavedDocument, Option<Timestamp>), b: &(SavedDocument, Option<Timestamp>)| {
            standard.compare(&a.0.name, &b.0.name)
        };
        let by_date = |a: &(SavedDocument, Option<Timestamp>), b: &(SavedDocument, Option<Timestamp>)| a.1.cmp(&b.1);
        let less = |a: &(SavedDocument, Option<Timestamp>), b: &(SavedDocument, Option<Timestamp>)| {
            let first = if self.column == DocumentColumn::Name { by_name(a, b) } else { by_date(a, b) };
            if first != Ordering::Equal {
                return if self.ascending { first == Ordering::Less } else { first == Ordering::Greater };
            }
            let second = if self.column == DocumentColumn::Name { by_date(a, b) } else { by_name(a, b) };
            if second == Ordering::Equal { order::swift(&a.0.file, &b.0.file).is_lt() } else { second == Ordering::Less }
        };
        keyed.sort_by(|a, b| order::by_less(a, b, less));
        keyed.into_iter().map(|(document, _)| document).collect()
    }
}

/// What changed in a document since the version before it in its line (`doc version changes`): its parts (pages,
/// slides, sheets, or the sections or paragraphs of a Word or text file) as same, changed or new, and the parts of
/// the earlier one that are gone. Text only; `compared` false with a `reason` when there is none.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VersionChanges {
    pub document: VersionPlace,
    #[serde(default)]
    pub against: Option<VersionPlace>,
    pub compared: bool,
    #[serde(default)]
    pub reason: Option<String>,
    /// "page", "slide", "sheet", "section" or "paragraph".
    #[serde(default)]
    pub unit: Option<String>,
    pub same: i64,
    pub changed: i64,
    pub added: i64,
    /// The parts of this version without text (a picture, a chart): not compared, and counted in none of the above.
    pub no_text: i64,
    #[serde(default)]
    pub note: Option<String>,
    /// Whether the parts are pages of both files, which can be shown as pictures side by side.
    pub paged: bool,
    pub removed: Vec<GonePart>,
    pub pages: Vec<VersionPart>,
    #[serde(default)]
    pub pair: Option<VersionPair>,
}

/// `VersionChanges.Place`
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct VersionPlace {
    pub name: String,
    pub file: String,
    #[serde(default)]
    pub number: Option<i64>,
}

/// `VersionChanges.Run`: a run of words of a changed part: "same", "removed" or "added".
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct WordRun {
    pub kind: String,
    pub text: String,
}

/// `VersionChanges.Part`
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VersionPart {
    pub page: i64,
    pub title: String,
    /// "same", "changed" or "new"; "unknown" when the two files have pages but no text to compare.
    pub state: String,
    /// The part of the earlier version it matches.
    #[serde(default)]
    pub was: Option<i64>,
    #[serde(default)]
    pub empty: Option<bool>,
    /// Given only for the parts asked for (`--pages`).
    #[serde(default)]
    pub text: Option<String>,
    #[serde(default)]
    pub cut: Option<bool>,
    #[serde(default)]
    pub words: Option<Vec<WordRun>>,
    /// Pictures of the page and of the page it was in the earlier version (`--pictures`), in the tool's folder.
    #[serde(default)]
    pub picture: Option<String>,
    #[serde(default)]
    pub picture_before: Option<String>,
}

impl VersionPart {
    pub fn id(&self) -> i64 {
        self.page
    }
}

/// `VersionChanges.Gone`: a part of the earlier version that is gone.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct GonePart {
    pub page: i64,
    pub title: String,
    /// Given only when asked for (`--removed`).
    #[serde(default)]
    pub text: Option<String>,
    #[serde(default)]
    pub cut: Option<bool>,
    #[serde(default)]
    pub picture: Option<String>,
}

impl GonePart {
    /// Apart from the ids of the parts of this version, which are drawn in the same row.
    pub fn id(&self) -> i64 {
        -self.page
    }
}

/// `VersionChanges.Pair`: two parts the user chose to see together (`--pair`): a part of this version and one of
/// the earlier.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VersionPair {
    pub page: i64,
    pub was: i64,
    pub title: String,
    pub was_title: String,
    pub text: String,
    #[serde(default)]
    pub cut: Option<bool>,
    pub words: Vec<WordRun>,
    #[serde(default)]
    pub picture: Option<String>,
    #[serde(default)]
    pub picture_before: Option<String>,
}

/// `VersionChanges.Step`: one step of walking through what changed: a part of this version, or one of the earlier
/// that is gone; or the two together that the user chose to compare (a part of this version, a part of the earlier).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Step {
    Part(i64),
    Gone(i64),
    Pair { now: i64, old: i64 },
}

impl VersionChanges {
    /// The parts that are not the same, in the order of the document, then the ones that are gone.
    pub fn steps(&self) -> Vec<Step> {
        // Pages that were not compared (no text) are all looked at, by eye.
        if !self.compared {
            return self.pages.iter().map(|part| Step::Part(part.page)).collect();
        }
        self.pages
            .iter()
            .filter(|part| part.state != "same" && part.empty != Some(true))
            .map(|part| Step::Part(part.page))
            .chain(self.removed.iter().map(|gone| Step::Gone(gone.page)))
            .collect()
    }
}

/// The documents in the chosen order, kept until the documents or the order change: a view asks for them many times
/// while it draws one screen (once for every folder and row), and sorts once.
#[derive(Debug, Default)]
pub struct SortedDocuments {
    documents: Vec<SavedDocument>,
    sort: Option<DocumentSort>,
    value: Vec<SavedDocument>,
    sorts: usize,
}

impl SortedDocuments {
    pub fn new() -> Self {
        Self::default()
    }

    /// `callAsFunction`: the documents in this order, sorted again only when they or the order changed.
    pub fn get(&mut self, documents: &[SavedDocument], sort: DocumentSort) -> &[SavedDocument] {
        if self.sort == Some(sort) && self.documents == documents {
            return &self.value;
        }
        self.documents = documents.to_vec();
        self.sort = Some(sort);
        self.value = sort.sorted(documents);
        self.sorts += 1;
        &self.value
    }

    /// How many times a list was sorted; for the tests.
    pub fn sorts(&self) -> usize {
        self.sorts
    }
}
