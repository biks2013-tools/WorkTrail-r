//! Port of the small types of app/Sources/worktree-app/AppModel.swift that say what a window shows over its
//! content: the node's sections, the sheets, and what the trash dialog says. Words only; nothing is drawn here.

use crate::models::{MailFolder, RefreshAnswer, SavedDocument, SavedEmail, TreeItem};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum DetailTab {
    #[default]
    Notes,
    Files,
    Documents,
    Meetings,
    Emails,
    Attachments,
    References,
    Workstreams,
    Story,
}

impl DetailTab {
    pub const ALL: [DetailTab; 9] = [DetailTab::Notes, DetailTab::Files, DetailTab::Documents, DetailTab::Meetings, DetailTab::Emails, DetailTab::Attachments, DetailTab::References, DetailTab::Workstreams, DetailTab::Story];

    pub fn id(self) -> &'static str {
        match self {
            DetailTab::Notes => "notes",
            DetailTab::Files => "files",
            DetailTab::Documents => "documents",
            DetailTab::Meetings => "meetings",
            DetailTab::Emails => "emails",
            DetailTab::Attachments => "attachments",
            DetailTab::References => "references",
            DetailTab::Workstreams => "workstreams",
            DetailTab::Story => "story",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            DetailTab::Notes => "Notes",
            DetailTab::Files => "Files",
            DetailTab::Documents => "Documents",
            DetailTab::Meetings => "Meetings",
            DetailTab::Emails => "Emails",
            DetailTab::Attachments => "Attachments",
            DetailTab::References => "References",
            DetailTab::Workstreams => "Workstreams",
            DetailTab::Story => "Project Narrative",
        }
    }

    /// The tab a search hit of this type is shown in; none for a type that has no tab of its own.
    pub fn of_hit(kind: &str) -> Option<DetailTab> {
        Some(match kind {
            "note" => DetailTab::Notes,
            "document" => DetailTab::Documents,
            "file" => DetailTab::Files,
            "email" => DetailTab::Emails,
            "attachment" => DetailTab::Attachments,
            "meeting" | "transcript" => DetailTab::Meetings,
            _ => return None,
        })
    }
}

/// A note of the user's on one thing a node holds, as it is when its editor opens.
#[derive(Debug, Clone, PartialEq)]
pub struct NoteEdit {
    /// What the note is about, as the user knows it (a file name, an email's subject).
    pub title: String,
    /// The node that holds the thing, by path.
    pub node: String,
    /// Where the thing is on disk.
    pub path: String,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq)]
pub enum MailFolderMode {
    New,
    Rename(String),
    Remove(MailFolder),
}

/// Naming a new folder (and filing what was chosen in it), renaming one, or removing one.
#[derive(Debug, Clone, PartialEq)]
pub struct MailFolderEdit {
    pub mode: MailFolderMode,
    pub emails: Vec<SavedEmail>,
    pub files: Vec<String>,
}

/// A node whose own folders are offered for adding, instead of the whole tree's.
#[derive(Debug, Clone, PartialEq)]
pub struct AdoptScope {
    pub path: String,
    pub dir: String,
    pub title: String,
}

#[derive(Debug, Clone, PartialEq)]
pub enum ActiveSheet {
    NewNode { parent: Option<TreeItem> },
    Rename(TreeItem),
    Move(TreeItem),
    LinkMeeting,
    AddReference,
    Adopt,
    AdoptUnder(AdoptScope),
    Updated(RefreshAnswer),
    Note(NoteEdit),
    CleanDisclaimers { emails: Vec<SavedEmail>, scope: Option<String> },
    MailFolder(MailFolderEdit),
    MailDocuments { chosen: Vec<String> },
    AttachmentReview,
    ProjectSettings(TreeItem),
}

/// A chosen folder that a cloud service syncs, waiting for the user's yes.
#[derive(Debug, Clone, PartialEq)]
pub struct PendingRoot {
    pub path: String,
    pub service: String,
}

/// Chosen folders for project collections of which some are synced, waiting for the user's yes.
#[derive(Debug, Clone, PartialEq)]
pub struct PendingTop {
    pub paths: Vec<String>,
    /// The synced ones, each with its service: "path (service)".
    pub synced: Vec<String>,
}

/// Where the assistant is shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum AssistantPlacement {
    #[default]
    Hidden,
    Panel,
    Window,
}

/// A saved attachment named for the trash: its node, its name and its file.
#[derive(Debug, Clone, PartialEq)]
pub struct TrashFile {
    pub node: String,
    pub name: String,
    pub file: String,
}

/// What the user asked to move to the trash from a list of the node, shown in one dialog. The dialog's buttons
/// answer to Return (move) and Escape (cancel), as every confirmation.
#[derive(Debug, Clone, PartialEq)]
pub enum TrashRequest {
    Documents(Vec<SavedDocument>),
    Attachments(Vec<TrashFile>),
    Email(Box<SavedEmail>),
}

impl TrashRequest {
    pub fn title(&self) -> String {
        match self {
            TrashRequest::Documents(documents) if documents.len() == 1 => format!("Move “{}” to the trash?", documents[0].name),
            TrashRequest::Documents(documents) => format!("Move {} documents to the trash?", documents.len()),
            TrashRequest::Attachments(files) if files.len() == 1 => format!("Move “{}” to the trash?", files[0].name),
            TrashRequest::Attachments(files) => format!("Move {} attachments to the trash?", files.len()),
            TrashRequest::Email(email) => format!("Move “{}” to the trash?", email.subject),
        }
    }

    pub fn message(&self) -> String {
        match self {
            TrashRequest::Documents(documents) if documents.len() == 1 => {
                let document = &documents[0];
                if document.is_attachment() {
                    "It is an attachment of a saved email: the file goes to the tree's .trash folder, the email stays."
                } else if document.is_own_file() {
                    "It is a file of the node's folder: it is moved to the tree's .trash folder, not erased."
                } else {
                    "It is moved to the tree's .trash folder, not erased."
                }
                .to_string()
            }
            TrashRequest::Documents(documents) => {
                let mut out = documents.iter().take(12).map(|document| format!("• {}", document.name)).collect::<Vec<_>>().join("\n");
                if documents.len() > 12 {
                    out.push_str(&format!("\n…and {} more", documents.len() - 12));
                }
                out.push_str("\n\nThey are moved to the tree's .trash folder, not erased.");
                if documents.iter().any(SavedDocument::is_attachment) {
                    out.push_str(" Attachments go without their emails, which stay.");
                }
                out
            }
            TrashRequest::Attachments(files) => format!("{} to the tree's .trash folder, not erased. The emails stay, and the mailbox is not touched.", if files.len() == 1 { "The file goes" } else { "The files go" }),
            TrashRequest::Email(email) => {
                let saved = email.saved_attachments().len();
                if saved == 0 {
                    "The saved copy goes to the tree's .trash folder. The mailbox is not touched.".to_string()
                } else {
                    format!("The saved copy and its {saved} attachment(s) go to the tree's .trash folder. The mailbox is not touched.")
                }
            }
        }
    }
}
