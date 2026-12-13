//! The JSON shapes of WorkTrail-r: what every command answers, as upstream (Worktree) writes it, field for field
//! and in the same order. A user interface draws these; the command line prints them.
//!
//! `Option` fields are written as `null` when empty, as upstream writes `?? null`.

use serde::Serialize;
use serde_json::{Map, Value};

/// What a failed command writes on stderr: `{"error": {"kind", "message"}}`.
#[derive(Debug, Clone, Serialize)]
pub struct ErrorBody {
    pub error: ErrorInner,
}

#[derive(Debug, Clone, Serialize)]
pub struct ErrorInner {
    pub kind: String,
    pub message: String,
}

/// Whether a node's folder is under git: "own" when the folder is a repository itself, "inside" when it is within
/// the repository of a folder above it.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct GitState {
    pub state: String,
    pub root: String,
}

/// Port of `nodeSummary` (src/store.ts).
#[derive(Debug, Clone, Serialize)]
pub struct NodeSummary {
    pub id: String,
    pub path: String,
    pub kind: String,
    pub title: String,
    pub status: Option<String>,
    pub tags: Vec<String>,
    pub folder: String,
    pub external: bool,
    pub hidden: bool,
    pub archived: bool,
    pub git: Option<GitState>,
}

#[derive(Debug, Clone, Serialize)]
pub struct InitResult {
    pub root: String,
    pub created: bool,
}

/// One node of `tree --json`: its summary, its counts and the nodes under it.
#[derive(Debug, Clone, Serialize)]
pub struct TreeEntry {
    #[serde(flatten)]
    pub summary: NodeSummary,
    pub meetings: usize,
    pub emails: usize,
    pub documents: usize,
    pub references: usize,
    pub children: Vec<TreeEntry>,
}

#[derive(Debug, Clone, Serialize)]
pub struct TreeView {
    pub root: String,
    pub node: Option<NodeSummary>,
    pub children: Vec<TreeEntry>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ScannedNode {
    pub id: Value,
    pub kind: Value,
    pub title: Value,
}

/// Port of `ScannedFolder` (src/store.ts).
#[derive(Debug, Clone, Serialize)]
pub struct ScannedFolder {
    pub name: String,
    pub dir: String,
    pub path: String,
    pub node: Option<ScannedNode>,
    pub files: usize,
    pub folders: usize,
    pub more: bool,
    pub unreadable: bool,
    pub external: bool,
    pub children: Vec<ScannedFolder>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ScanResult {
    pub folder: String,
    pub initialised: bool,
    pub children: Vec<ScannedFolder>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Adopted {
    pub id: String,
    pub path: String,
    pub kind: String,
    pub title: String,
    pub folder: String,
    pub implied: bool,
    pub restored: bool,
}

/// Port of `AdoptResult` (src/store.ts).
#[derive(Debug, Clone, Serialize)]
pub struct AdoptResult {
    pub root: String,
    pub initialised: bool,
    pub adopted: Vec<Adopted>,
    pub already: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct RefreshFolder {
    pub path: String,
    pub folder: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct Reconnected {
    pub id: String,
    pub path: String,
    pub kind: String,
    pub title: String,
    pub folder: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct Retitled {
    pub id: String,
    pub path: String,
    pub from: String,
    pub to: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct PlainFolder {
    pub path: String,
    pub folder: String,
    pub new: bool,
}

/// Port of `RefreshResult` (src/store.ts).
#[derive(Debug, Clone, Default, Serialize)]
pub struct RefreshResult {
    pub folders: Vec<RefreshFolder>,
    pub reconnected: Vec<Reconnected>,
    pub retitled: Vec<Retitled>,
    pub plain: Vec<PlainFolder>,
}

/// What `refresh` answers.
#[derive(Debug, Clone, Serialize)]
pub struct RefreshView {
    pub node: Option<NodeSummary>,
    #[serde(rename = "dryRun")]
    pub dry_run: bool,
    #[serde(flatten)]
    pub result: RefreshResult,
    #[serde(rename = "newFolders")]
    pub new_folders: usize,
}

#[derive(Debug, Clone, Serialize)]
pub struct TopAdded {
    #[serde(flatten)]
    pub summary: NodeSummary,
    #[serde(rename = "nodeCreated")]
    pub node_created: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct TopAddResult {
    pub root: String,
    pub added: Vec<TopAdded>,
}

#[derive(Debug, Clone, Serialize)]
pub struct TopRemoved {
    pub removed: String,
    pub folder: String,
    pub nodes: usize,
}

#[derive(Debug, Clone, Serialize)]
pub struct TopListed {
    pub folder: String,
    pub present: bool,
    pub node: Option<NodeSummary>,
}

/// A reference's other end: the node, or `{id, missing: true}` when it is gone.
#[derive(Debug, Clone, Serialize)]
#[serde(untagged)]
pub enum RefTarget {
    Node(NodeSummary),
    Missing { id: String, missing: bool },
}

#[derive(Debug, Clone, Serialize)]
pub struct OutgoingRef {
    pub to: RefTarget,
    pub note: Option<String>,
    pub added: Value,
}

#[derive(Debug, Clone, Serialize)]
pub struct IncomingRef {
    pub from: NodeSummary,
    pub note: Option<String>,
    pub added: Value,
}

/// Port of `refView` (src/main.ts).
#[derive(Debug, Clone, Serialize)]
pub struct RefView {
    pub outgoing: Vec<OutgoingRef>,
    pub incoming: Vec<IncomingRef>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ShownMeeting {
    pub title: Value,
    pub date: Value,
    pub folder: Value,
    pub note: Value,
}

#[derive(Debug, Clone, Serialize)]
pub struct ShownDocument {
    pub name: String,
    pub size: u64,
    pub modified: String,
}

#[derive(Debug, Clone, Serialize)]
/// A field that email.json does not have is left out, as upstream leaves it.
pub struct ShownEmail {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub key: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub subject: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub from: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sent: Option<Value>,
    pub attachments: usize,
}

/// What `node show` answers.
#[derive(Debug, Clone, Serialize)]
pub struct NodeShown {
    #[serde(flatten)]
    pub summary: NodeSummary,
    pub created: Value,
    pub updated: Value,
    #[serde(rename = "mailChecked")]
    pub mail_checked: Value,
    #[serde(rename = "mailboxFolder")]
    pub mailbox_folder: Value,
    pub parent: Option<NodeSummary>,
    pub children: Vec<NodeSummary>,
    pub references: RefView,
    pub notes: Option<String>,
    pub meetings: Vec<ShownMeeting>,
    pub documents: Vec<ShownDocument>,
    pub emails: Vec<ShownEmail>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Renamed {
    pub id: String,
    pub title: String,
    pub folder: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct Moved {
    pub id: String,
    pub title: String,
    pub from: String,
    pub folder: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct BrokenRef {
    pub from: String,
    pub to: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct Removed {
    pub removed: Vec<String>,
    #[serde(rename = "movedTo")]
    pub moved_to: String,
    #[serde(rename = "referencesNowBroken")]
    pub references_now_broken: Vec<BrokenRef>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ReleasedNode {
    pub id: String,
    pub path: String,
    pub folder: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct Released {
    pub released: Vec<ReleasedNode>,
    #[serde(rename = "referencesNowBroken")]
    pub references_now_broken: Vec<BrokenRef>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Ordered {
    pub parent: String,
    pub ordered: bool,
    pub children: Vec<NodeSummary>,
}

#[derive(Debug, Clone, Serialize)]
pub struct NoteAdded {
    pub node: String,
    pub notes: String,
    pub added: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct NoteShown {
    pub node: String,
    pub notes: Option<String>,
    pub text: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct RefAdded {
    pub from: NodeSummary,
    pub to: NodeSummary,
    pub note: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct RefRemoved {
    pub from: String,
    pub removed: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct RefListed {
    pub node: NodeSummary,
    #[serde(flatten)]
    pub refs: RefView,
}

/// A JSON object whose keys keep the order they were written in, and the keys this program does not know.
pub type Object = Map<String, Value>;

/// Something that was removed: a node, a saved email, a document, a file or a folder.
#[derive(Debug, Clone, Serialize)]
pub struct Trashed {
    /// Its name in the trash: what `trash restore` and `trash delete` take.
    pub id: String,
    /// The name it had.
    pub name: String,
    pub removed: Option<String>,
    /// Where it was, when the tool recorded it.
    pub from: Option<String>,
    pub path: String,
    pub folder: bool,
    pub files: u64,
    pub bytes: u64,
    /// The folder whose `.trash` holds it.
    pub home: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct TrashRestored {
    pub restored: String,
    pub to: String,
    pub folder: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub attachment: Option<bool>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ErasedItem {
    pub id: String,
    pub name: String,
    pub path: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct TrashErased {
    pub erased: Vec<ErasedItem>,
    pub items: u64,
    pub files: u64,
    pub bytes: u64,
}

/// A file or a folder of the user under a node.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FileRow {
    pub node: String,
    /// From the node's folder, joined with "/".
    pub path: String,
    pub name: String,
    /// "file" or "folder".
    #[serde(rename = "type")]
    pub kind: String,
    /// 0 for what is directly in the node's folder.
    pub depth: usize,
    /// Bytes; 0 for a folder.
    pub size: u64,
    pub modified: String,
    /// What it counts as: its own mark, or the mark of the nearest folder above it.
    pub role: Option<String>,
    /// The mark put on this very file or folder.
    pub marked: Option<String>,
    pub hidden: bool,
    pub hidden_here: bool,
    pub note: Option<String>,
    pub text: bool,
    pub file: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct FilesMarked {
    pub node: String,
    #[serde(rename = "as")]
    pub role: String,
    pub marked: Vec<FileRow>,
}

#[derive(Debug, Clone, Serialize)]
pub struct FilesHidden {
    pub node: String,
    pub hidden: Vec<FileRow>,
}

#[derive(Debug, Clone, Serialize)]
pub struct FilesShown {
    pub node: String,
    pub shown: Vec<FileRow>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Annotated {
    pub node: String,
    pub path: String,
    pub note: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct FileMoved {
    pub from: String,
    pub to: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct FilesMoved {
    pub node: String,
    pub to: String,
    pub moved: Vec<FileMoved>,
}

#[derive(Debug, Clone, Serialize)]
pub struct AttachmentCopied {
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub email: Option<Value>,
    pub to: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct AttachmentsCopied {
    pub node: String,
    pub to: String,
    pub copied: Vec<AttachmentCopied>,
}

#[derive(Debug, Clone, Serialize)]
pub struct FileRenamed {
    pub node: String,
    pub from: String,
    pub to: String,
    pub file: FileRow,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FileRemoved {
    pub path: String,
    pub moved_to: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct FilesRemoved {
    pub node: String,
    pub removed: Vec<FileRemoved>,
}

/// A file of a working folder (`<node>/_work/<task>/`).
#[derive(Debug, Clone, Serialize)]
pub struct WorkFile {
    pub task: String,
    pub name: String,
    /// From the node's folder.
    pub path: String,
    pub file: String,
    pub size: u64,
}

#[derive(Debug, Clone, Serialize)]
pub struct WorkWritten {
    #[serde(flatten)]
    pub file: WorkFile,
    pub replaced: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct WorkTask {
    pub task: String,
    pub files: Vec<WorkFile>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkCleared {
    pub node: String,
    pub task: String,
    pub files: usize,
    pub moved_to: String,
}

/// A file or a folder copied into a node from outside.
#[derive(Debug, Clone, Serialize)]
pub struct AddedFile {
    pub from: String,
    pub path: String,
    pub name: String,
    #[serde(rename = "type")]
    pub kind: String,
    pub file: String,
    /// For a folder: how many files it brought, and how many entries were left out.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub files: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub skipped: Option<usize>,
}

#[derive(Debug, Clone, Serialize)]
pub struct FilesAdded {
    pub node: String,
    pub to: String,
    pub added: Vec<AddedFile>,
}

/// A document's place in a line of versions the user made: which version it is (1 is the oldest), of how many,
/// and the files of the one before and the one after.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct DocumentVersion {
    pub number: usize,
    pub of: usize,
    pub previous: Option<String>,
    pub next: Option<String>,
}

/// A document of a node.
#[derive(Debug, Clone, Serialize)]
pub struct DocumentRow {
    pub node: String,
    /// The file name; for a file in a subfolder of the node, its path from the node ("Contracts/offer.pdf").
    pub name: String,
    pub size: u64,
    pub modified: String,
    /// For a saved attachment: when its email was sent. Else null.
    pub sent: Value,
    pub text: bool,
    pub file: String,
    /// "documents" (in `_documents`), "folder" (a file of the node marked as a document) or "attachment".
    pub location: String,
    pub note: Option<String>,
    /// In the node's History: reported, never left out.
    pub archived: bool,
    /// The folder of the node's documents it is in, or "" for none.
    pub folder: String,
    pub version: Option<DocumentVersion>,
}

#[derive(Debug, Clone, Serialize)]
pub struct DocumentWritten {
    #[serde(flatten)]
    pub document: DocumentRow,
    pub replaced: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct DocumentShown {
    #[serde(flatten)]
    pub document: DocumentRow,
    pub content: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct DocumentRenamed {
    #[serde(flatten)]
    pub document: DocumentRow,
    pub from: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct DocumentFolderRow {
    pub node: String,
    /// The folder's path among the node's documents: "Contracts/2026".
    pub path: String,
    pub name: String,
    /// How many documents are directly in it, of both kinds.
    pub documents: usize,
    /// The folder on disk, under `_documents`.
    pub file: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct DocumentFolderRenamed {
    #[serde(flatten)]
    pub folder: DocumentFolderRow,
    pub from: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DocumentFolderRemoved {
    pub node: String,
    pub removed: String,
    pub moved_up: usize,
    pub to: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct DocumentsMoved {
    pub node: String,
    pub folder: Option<String>,
    pub moved: Vec<String>,
    pub already: usize,
}

#[derive(Debug, Clone, Serialize)]
pub struct VersionStep {
    pub number: usize,
    pub name: String,
    pub file: String,
    pub date: Value,
    pub location: String,
    pub folder: String,
    pub archived: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct VersionLine {
    pub node: String,
    pub latest: String,
    pub versions: Vec<VersionStep>,
}

#[derive(Debug, Clone, Serialize)]
pub struct VersionsLinked {
    pub node: String,
    pub linked: Vec<String>,
    pub line: Vec<VersionStep>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VersionsUnlinked {
    pub node: String,
    pub unlinked: Vec<String>,
    pub not_in_a_line: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct DocumentsArchived {
    pub node: String,
    pub archived: bool,
    pub documents: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DocumentRemoved {
    pub node: String,
    pub removed: String,
    pub moved_to: String,
}

/// `doc remove` answers one object for one name and a list for several.
#[derive(Debug, Clone, Serialize)]
#[serde(untagged)]
pub enum DocumentsRemoved {
    One(DocumentRemoved),
    Many(Vec<DocumentRemoved>),
}

#[derive(Debug, Clone, Serialize)]
pub struct DocumentAdded {
    pub from: String,
    pub name: String,
    pub file: String,
    pub folder: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct DocumentsAdded {
    pub node: String,
    pub added: Vec<DocumentAdded>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ArchiveEntry {
    pub name: String,
    pub size: u64,
    pub modified: Option<String>,
    pub folder: bool,
}

/// What a ZIP file holds, without unpacking it.
#[derive(Debug, Clone, Serialize)]
pub struct ArchiveListing {
    pub node: String,
    pub file: String,
    pub entries: Vec<ArchiveEntry>,
    pub files: usize,
    pub size: u64,
}

#[derive(Debug, Clone, Serialize)]
pub struct SkippedEntry {
    pub name: String,
    pub why: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct Unzipped {
    pub node: String,
    pub file: String,
    pub to: String,
    pub files: Vec<String>,
    pub skipped: Vec<SkippedEntry>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Zipped {
    pub node: String,
    pub file: String,
    pub size: u64,
    pub entries: Vec<String>,
}

/// A part of a file's text.
#[derive(Debug, Clone, Serialize)]
pub struct FileShown {
    pub node: String,
    pub path: String,
    pub file: String,
    /// "text", or "docx", "xlsx", "pptx".
    pub kind: String,
    /// The length of the whole text, in UTF-16 units (as upstream counts).
    pub characters: u64,
    pub offset: u64,
    pub text: String,
    /// Where to read on from, or null when this was the end.
    pub next: Option<u64>,
}
