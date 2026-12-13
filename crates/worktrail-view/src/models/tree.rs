//! Port of app/Sources/WorktreeKit/Models.swift (the tree: nodes, a node's detail, notes, scanning, adopting,
//! search hits and `refresh`)

use serde::Deserialize;

/// What a node is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum NodeKind {
    Folder,
    Project,
    Topic,
}

impl NodeKind {
    /// Every kind, in the Swift's order (`CaseIterable`).
    pub const ALL: [NodeKind; 3] = [NodeKind::Folder, NodeKind::Project, NodeKind::Topic];

    /// The raw value: "folder", "project", "topic".
    pub fn id(&self) -> &'static str {
        match self {
            NodeKind::Folder => "folder",
            NodeKind::Project => "project",
            NodeKind::Topic => "topic",
        }
    }

    pub fn label(&self) -> &'static str {
        match self {
            NodeKind::Folder => "Folder",
            NodeKind::Project => "Project",
            NodeKind::Topic => "Topic",
        }
    }

    /// The SF Symbol the app draws it with.
    pub fn symbol(&self) -> &'static str {
        match self {
            NodeKind::Folder => "folder",
            NodeKind::Project => "square.stack.3d.up",
            NodeKind::Topic => "bubble.left.and.text.bubble.right",
        }
    }
}

/// `tree --json`
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct TreeAnswer {
    pub root: String,
    pub children: Vec<TreeItem>,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct TreeItem {
    pub id: String,
    pub path: String,
    pub kind: NodeKind,
    pub title: String,
    #[serde(default)]
    pub status: Option<String>,
    pub tags: Vec<String>,
    pub meetings: i64,
    pub emails: i64,
    pub documents: i64,
    pub references: i64,
    pub children: Vec<TreeItem>,
    /// The node's folder on disk.
    #[serde(default)]
    pub folder: Option<String>,
    /// A top-level node whose folder is outside the tree's own folder.
    #[serde(default)]
    pub external: Option<bool>,
    /// Marked as not to be shown (`node hide`).
    #[serde(default)]
    pub hidden: Option<bool>,
    /// In the History of the node above it (`node archive`).
    #[serde(default)]
    pub archived: Option<bool>,
    #[serde(default)]
    pub git: Option<TreeItemGit>,
}

/// `TreeItem.Git`: under git, `state` is "own" (the folder is a repository) or "inside" (within the repository at
/// `root`).
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct TreeItemGit {
    pub state: String,
    pub root: String,
}

impl TreeItem {
    pub fn is_external(&self) -> bool {
        self.external == Some(true)
    }

    pub fn is_hidden(&self) -> bool {
        self.hidden == Some(true)
    }

    pub fn is_archived(&self) -> bool {
        self.archived == Some(true)
    }

    /// None for a leaf, so an outline shows no disclosure arrow.
    pub fn children_or_nil(&self) -> Option<&[TreeItem]> {
        if self.children.is_empty() { None } else { Some(&self.children) }
    }

    /// The node and every node under it, depth first.
    pub fn flattened(&self) -> Vec<TreeItem> {
        let mut all = vec![self.clone()];
        for child in &self.children {
            all.extend(child.flattened());
        }
        all
    }
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct NodeSummary {
    pub id: String,
    pub path: String,
    pub kind: NodeKind,
    pub title: String,
    #[serde(default)]
    pub status: Option<String>,
    pub tags: Vec<String>,
    /// The node's folder on disk.
    #[serde(default)]
    pub folder: Option<String>,
}

/// `node show`
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NodeDetail {
    pub id: String,
    pub path: String,
    pub kind: NodeKind,
    pub title: String,
    #[serde(default)]
    pub status: Option<String>,
    pub tags: Vec<String>,
    pub folder: String,
    pub created: String,
    pub updated: String,
    /// When the node's emails were last updated from the mailbox (`email checked`); None when never.
    #[serde(default)]
    pub mail_checked: Option<String>,
    /// The mailbox folder (m365mail path) that gathers the node's emails (`email inbox`); None when none.
    #[serde(default)]
    pub mailbox_folder: Option<String>,
    pub children: Vec<NodeSummary>,
    pub references: NodeReferences,
}

/// `NodeDetail.Outgoing`: a reference from the node to another.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct OutgoingReference {
    pub to: ReferenceTarget,
    #[serde(default)]
    pub note: Option<String>,
    pub added: String,
}

impl OutgoingReference {
    pub fn id(&self) -> &str {
        &self.to.id
    }
}

/// `NodeDetail.Outgoing.Target`
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct ReferenceTarget {
    pub id: String,
    #[serde(default)]
    pub path: Option<String>,
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub kind: Option<NodeKind>,
    #[serde(default)]
    pub missing: Option<bool>,
}

/// `NodeDetail.Incoming`: a reference from another node to this one.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct IncomingReference {
    pub from: NodeSummary,
    #[serde(default)]
    pub note: Option<String>,
    pub added: String,
}

impl IncomingReference {
    pub fn id(&self) -> &str {
        &self.from.id
    }
}

/// `NodeDetail.References`
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct NodeReferences {
    pub outgoing: Vec<OutgoingReference>,
    pub incoming: Vec<IncomingReference>,
}

/// `note show`
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct NotesAnswer {
    #[serde(default)]
    pub notes: Option<String>,
    pub text: String,
}

/// `scan <folder>`
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct ScanAnswer {
    pub folder: String,
    pub initialised: bool,
    pub children: Vec<ScannedFolder>,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct ScannedFolder {
    pub name: String,
    /// The folder itself, absolute.
    pub dir: String,
    /// From the scanned folder, joined with "/".
    pub path: String,
    #[serde(default)]
    pub node: Option<ScannedNode>,
    pub files: i64,
    pub folders: i64,
    /// The subfolders were not listed (the scan's depth ended here).
    pub more: bool,
    pub unreadable: bool,
    /// A top-level folder of the tree that is outside the tree's own folder.
    #[serde(default)]
    pub external: Option<bool>,
    pub children: Vec<ScannedFolder>,
}

impl ScannedFolder {
    pub fn id(&self) -> &str {
        &self.path
    }
}

/// `ScannedFolder.Node`
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct ScannedNode {
    pub id: String,
    pub kind: NodeKind,
    pub title: String,
}

/// `adopt`
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct AdoptAnswer {
    pub root: String,
    pub initialised: bool,
    pub adopted: Vec<Adopted>,
    pub already: Vec<String>,
}

/// `AdoptAnswer.Adopted`
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Adopted {
    pub id: String,
    pub path: String,
    pub kind: NodeKind,
    pub implied: bool,
}

/// A row of `search`
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct SearchHit {
    pub node: String,
    #[serde(rename = "id")]
    pub node_id: String,
    #[serde(rename = "type")]
    pub r#type: String,
    #[serde(rename = "where")]
    pub location: String,
    pub text: String,
}

impl SearchHit {
    pub fn id(&self) -> String {
        format!("{}|{}|{}|{}", self.node_id, self.r#type, self.location, self.text)
    }
}

/// `refresh [<node>]`
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RefreshAnswer {
    #[serde(default)]
    pub node: Option<NodeSummary>,
    pub folders: Vec<RefreshFolder>,
    pub reconnected: Vec<Reconnected>,
    pub retitled: Vec<Retitled>,
    pub plain: Vec<PlainFolder>,
    pub new_folders: i64,
}

impl RefreshAnswer {
    /// Nothing in the tree had to change and no folder is new.
    pub fn is_unchanged(&self) -> bool {
        self.folders.is_empty() && self.reconnected.is_empty() && self.retitled.is_empty() && self.new_folders == 0
    }
}

/// `RefreshAnswer.Folder`
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct RefreshFolder {
    pub path: String,
    pub folder: String,
}

impl RefreshFolder {
    pub fn id(&self) -> &str {
        &self.path
    }
}

/// `RefreshAnswer.Reconnected`
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Reconnected {
    pub id: String,
    pub path: String,
    pub kind: NodeKind,
    pub title: String,
}

/// `RefreshAnswer.Retitled`
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Retitled {
    pub id: String,
    pub path: String,
    pub from: String,
    pub to: String,
}

/// `RefreshAnswer.Plain`
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct PlainFolder {
    pub path: String,
    pub folder: String,
    pub new: bool,
}

impl PlainFolder {
    pub fn id(&self) -> &str {
        &self.path
    }
}
