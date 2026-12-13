//! Port of app/Sources/WorktreeKit/Models.swift (mail: mailbox folders, collect and gather, saved emails and
//! attachments, disclaimers, the review of attachments, the node's mail folders, the attachments' sort, mailbox
//! search results and a peek)

use std::cmp::Ordering;

use serde::Deserialize;

use crate::order;
use crate::text;

/// A mailbox folder's path ("Inbox/Projects/Alpha"): its own name and the folders it is under.
pub struct MailboxPath;

impl MailboxPath {
    pub fn name(path: &str) -> String {
        text::parts(path, '/').last().map_or_else(|| path.to_string(), |last| last.to_string())
    }

    /// "Inbox/Projects", or None for a folder at the top.
    pub fn parent(path: &str) -> Option<String> {
        let parts = text::parts(path, '/');
        (parts.len() > 1).then(|| parts[..parts.len() - 1].join("/"))
    }
}

/// A row of `email folders`: a folder of the mailbox.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct MailboxFolder {
    pub path: String,
    pub name: String,
    pub depth: i64,
    #[serde(default)]
    pub total: Option<i64>,
    #[serde(default)]
    pub unread: Option<i64>,
}

impl MailboxFolder {
    /// `MailboxFolder(path:name:depth:)`, without counts.
    pub fn new(path: impl Into<String>, name: impl Into<String>, depth: i64) -> Self {
        MailboxFolder { path: path.into(), name: name.into(), depth, total: None, unread: None }
    }

    pub fn id(&self) -> &str {
        &self.path
    }

    /// The folders whose path holds every word of `text` (case and accents do not matter), in their order.
    pub fn matching(folders: &[MailboxFolder], text: &str) -> Vec<MailboxFolder> {
        let words: Vec<&str> = text.split(char::is_whitespace).filter(|word| !word.is_empty()).collect();
        if words.is_empty() {
            return folders.to_vec();
        }
        let search = order::Search::new();
        folders.iter().filter(|folder| words.iter().all(|word| search.contains(&folder.path, word))).cloned().collect()
    }
}

/// The answer of `email collect`: the messages in a node's mailbox folder that the node does not hold, and, after
/// the user's yes, the ones saved into it.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CollectAnswer {
    pub node: String,
    pub folder: String,
    pub in_folder: i64,
    pub already_saved: i64,
    /// The folder holds more messages than were listed: the older ones were not looked at.
    pub partial: bool,
    pub to_save: Vec<CollectRow>,
    pub saved: Vec<CollectRow>,
    pub failed: Vec<CollectRow>,
}

impl CollectAnswer {
    pub fn id(&self) -> String {
        format!("{}\u{0}{}", self.node, self.folder)
    }
}

/// `CollectAnswer.Row`
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CollectRow {
    pub id: String,
    pub key: String,
    pub subject: String,
    #[serde(default)]
    pub from: Option<Person>,
    #[serde(default)]
    pub sent: Option<String>,
    pub has_attachments: bool,
    pub meeting_request: bool,
    #[serde(default)]
    pub error: Option<String>,
}

/// `email gather`: the node's saved emails whose message is not in its mailbox folder, and what moved.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GatherAnswer {
    pub node: String,
    pub folder: String,
    pub to_move: Vec<GatherRow>,
    pub already_there: i64,
    /// In the mailbox's Deleted Items: listed apart, never moved.
    #[serde(default)]
    pub deleted: Option<Vec<GatherRow>>,
    pub not_in_mailbox: Vec<GatherRow>,
    pub moved: Vec<GatherRow>,
    pub failed: Vec<GatherRow>,
}

impl GatherAnswer {
    pub fn id(&self) -> String {
        format!("{}\u{0}{}", self.node, self.folder)
    }
}

/// `GatherAnswer.Row`
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GatherRow {
    pub key: String,
    pub subject: String,
    #[serde(default)]
    pub sent: Option<String>,
    #[serde(default)]
    pub error: Option<String>,
    /// The mailbox folder it is in now (before the move).
    #[serde(default)]
    pub current_folder: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Person {
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub address: Option<String>,
}

impl Person {
    pub fn display(&self) -> String {
        self.name.clone().or_else(|| self.address.clone()).unwrap_or_default()
    }
}

/// A row of `email list`; `email show` adds `text`.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SavedEmail {
    pub node: String,
    pub key: String,
    pub subject: String,
    #[serde(default)]
    pub from: Option<Person>,
    pub to: Vec<Person>,
    pub cc: Vec<Person>,
    #[serde(default)]
    pub sent: Option<String>,
    #[serde(default)]
    pub conversation_id: Option<String>,
    #[serde(default)]
    pub web_link: Option<String>,
    /// A meeting invitation, as m365mail marked it when it was saved (None: saved before the mark was kept).
    #[serde(default)]
    pub meeting_request: Option<bool>,
    #[serde(default)]
    pub note: Option<String>,
    /// When disclaimers were removed from its text (`email clean`); the text as saved is kept aside.
    #[serde(default)]
    pub cleaned: Option<String>,
    /// The user's folder for it (`email move`); None: none.
    #[serde(default)]
    pub mail_folder: Option<String>,
    /// Not to be listed unless hidden ones are asked for (`email hide`).
    #[serde(default)]
    pub hidden: Option<bool>,
    pub folder: String,
    pub body: String,
    pub attachments: Vec<SavedEmailAttachment>,
    #[serde(default)]
    pub text: Option<String>,
}

/// `SavedEmail.Attachment`
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct SavedEmailAttachment {
    pub name: String,
    pub size: i64,
    #[serde(default)]
    pub file: Option<String>,
    /// The user's note on the attachment.
    #[serde(default)]
    pub note: Option<String>,
}

impl SavedEmail {
    pub fn is_hidden(&self) -> bool {
        self.hidden == Some(true)
    }

    /// "<node>|<key>".
    pub fn id(&self) -> String {
        format!("{}|{}", self.node, self.key)
    }

    pub fn saved_attachments(&self) -> Vec<SavedEmailAttachment> {
        self.attachments.iter().filter(|attachment| attachment.file.is_some()).cloned().collect()
    }
}

/// One email of `email disclaimers`: the lines of its body.md and the parts of them found to be disclaimers.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct EmailDisclaimers {
    pub key: String,
    pub subject: String,
    #[serde(default)]
    pub from: Option<Person>,
    #[serde(default)]
    pub sent: Option<String>,
    pub hash: String,
    /// The first line of the text, after the headers.
    pub start: i64,
    pub lines: Vec<String>,
    pub parts: Vec<DisclaimerPart>,
}

/// `EmailDisclaimers.Part`
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct DisclaimerPart {
    /// "<from>-<to>", the lines (0-based) of body.md; what `email clean --lines` takes.
    pub id: String,
    pub from: i64,
    pub to: i64,
    pub reasons: Vec<String>,
    pub text: String,
}

/// A row of `attachment list`
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SavedAttachment {
    pub node: String,
    pub name: String,
    pub size: i64,
    pub file: String,
    /// The user's note on the attachment.
    #[serde(default)]
    pub note: Option<String>,
    /// Where it is filed: its own folder, else its email's; None: none.
    #[serde(default)]
    pub mail_folder: Option<String>,
    /// Whether it was filed apart from its email (`attachment move`).
    #[serde(default)]
    pub own_folder: Option<bool>,
    /// The user marked it as a document of the node (`attachment mark`).
    #[serde(default)]
    pub document: Option<bool>,
    /// In the node's History (`attachment archive`): shown apart, under the History row.
    #[serde(default)]
    pub archived: Option<bool>,
    pub email: AttachmentSource,
}

/// `SavedAttachment.Source`: the email it came with.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct AttachmentSource {
    pub key: String,
    pub subject: String,
    #[serde(default)]
    pub from: Option<Person>,
    #[serde(default)]
    pub sent: Option<String>,
}

impl SavedAttachment {
    pub fn is_document(&self) -> bool {
        self.document == Some(true)
    }

    pub fn is_archived(&self) -> bool {
        self.archived == Some(true)
    }

    pub fn id(&self) -> &str {
        &self.file
    }
}

/// The answer of `attachment review`: the saved attachments that a later one replaced.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct AttachmentReview {
    pub proposals: Vec<AttachmentProposal>,
    pub strong: i64,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AttachmentProposal {
    pub node: String,
    pub file: String,
    pub name: String,
    pub size: i64,
    #[serde(default)]
    pub sent: Option<String>,
    pub email: ProposalSource,
    /// "copy" (the same content), "older" (the same name, other content, earlier) or "similar" (the name differs in
    /// its version ending).
    pub reason: String,
    /// The tool stands behind it: a copy, or an older file of the same conversation.
    pub strong: bool,
    pub document: bool,
    pub replaced_by: ProposalCurrent,
}

/// `AttachmentProposal.Source`
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct ProposalSource {
    pub key: String,
    pub subject: String,
}

/// `AttachmentProposal.Current`: the attachment that takes its place, the current one.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct ProposalCurrent {
    pub file: String,
    pub name: String,
    #[serde(default)]
    pub sent: Option<String>,
    pub subject: String,
}

impl AttachmentProposal {
    pub fn id(&self) -> &str {
        &self.file
    }

    pub fn why(&self) -> &'static str {
        match self.reason.as_str() {
            "copy" => "The same content as the current one",
            "older" => {
                if self.strong {
                    "An earlier version in the same conversation"
                } else {
                    "The same name, sent earlier in another conversation"
                }
            }
            _ => "A similar name with another version ending, sent earlier",
        }
    }
}

/// A row of `email folder list`: one of the node's folders for emails and attachments.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct MailFolder {
    pub name: String,
    pub emails: i64,
    pub attachments: i64,
}

impl MailFolder {
    pub fn id(&self) -> &str {
        &self.name
    }
}

/// `extension SavedAttachment`: the columns of the attachments' table.
impl SavedAttachment {
    pub fn subject(&self) -> &str {
        &self.email.subject
    }

    pub fn sender(&self) -> String {
        self.email.from.as_ref().map(Person::display).unwrap_or_default()
    }

    /// ISO 8601, so that it sorts by time; "" when unknown.
    pub fn sent(&self) -> &str {
        self.email.sent.as_deref().unwrap_or("")
    }

    pub fn folder_name(&self) -> &str {
        self.mail_folder.as_deref().unwrap_or("")
    }
}

/// The columns the attachments' table can be sorted by, and the order chosen, as the app keeps it ("sent:asc").
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AttachmentSort {
    pub column: AttachmentColumn,
    pub ascending: bool,
}

/// `AttachmentSort.Column`
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AttachmentColumn {
    Name,
    Size,
    Email,
    From,
    Sent,
    Node,
    Folder,
}

impl AttachmentColumn {
    /// Every column, in the Swift's order (`CaseIterable`).
    pub const ALL: [AttachmentColumn; 7] = [
        AttachmentColumn::Name,
        AttachmentColumn::Size,
        AttachmentColumn::Email,
        AttachmentColumn::From,
        AttachmentColumn::Sent,
        AttachmentColumn::Node,
        AttachmentColumn::Folder,
    ];

    pub fn raw_value(&self) -> &'static str {
        match self {
            AttachmentColumn::Name => "name",
            AttachmentColumn::Size => "size",
            AttachmentColumn::Email => "email",
            AttachmentColumn::From => "from",
            AttachmentColumn::Sent => "sent",
            AttachmentColumn::Node => "node",
            AttachmentColumn::Folder => "folder",
        }
    }

    pub fn from_raw_value(raw: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|column| column.raw_value() == raw)
    }
}

/// The property of a row a table's column sorts by (the key path of the Swift's `KeyPathComparator`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AttachmentKey {
    Name,
    Size,
    Subject,
    Sender,
    Sent,
    Node,
    FolderName,
}

/// The Swift's `KeyPathComparator<SavedAttachment>`: a property and an order. Every string property is compared as
/// Finder does (`localizedStandard`: [`order::Standard`]), the size as a number.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AttachmentComparator {
    pub key: AttachmentKey,
    /// `SortOrder.forward`.
    pub forward: bool,
}

impl AttachmentComparator {
    pub fn compare(&self, a: &SavedAttachment, b: &SavedAttachment, standard: &order::Standard) -> Ordering {
        let order = match self.key {
            AttachmentKey::Name => standard.compare(&a.name, &b.name),
            AttachmentKey::Size => a.size.cmp(&b.size),
            AttachmentKey::Subject => standard.compare(a.subject(), b.subject()),
            AttachmentKey::Sender => standard.compare(&a.sender(), &b.sender()),
            // The Swift names no comparator here; a `KeyPathComparator` over a String then compares as
            // `localizedStandard` too (measured: "9" before "10", "a" before "B").
            AttachmentKey::Sent => standard.compare(a.sent(), b.sent()),
            AttachmentKey::Node => standard.compare(&a.node, &b.node),
            AttachmentKey::FolderName => standard.compare(a.folder_name(), b.folder_name()),
        };
        if self.forward { order } else { order.reverse() }
    }
}

impl AttachmentSort {
    pub fn new(column: AttachmentColumn, ascending: bool) -> Self {
        AttachmentSort { column, ascending }
    }

    /// The order the rows came in: by the time the email was sent, oldest first.
    pub const STANDARD: AttachmentSort = AttachmentSort { column: AttachmentColumn::Sent, ascending: true };

    /// "sent:asc", as the app keeps it; None for anything else.
    pub fn from_text(text: Option<&str>) -> Option<Self> {
        let parts = text::parts(text?, ':');
        if parts.len() != 2 || !["asc", "desc"].contains(&parts[1]) {
            return None;
        }
        Some(AttachmentSort::new(AttachmentColumn::from_raw_value(parts[0])?, parts[1] == "asc"))
    }

    pub fn text(&self) -> String {
        format!("{}:{}", self.column.raw_value(), if self.ascending { "asc" } else { "desc" })
    }

    /// For the table: names and subjects as Finder sorts them (numbers by value, case ignored).
    pub fn comparator(&self) -> AttachmentComparator {
        let key = match self.column {
            AttachmentColumn::Name => AttachmentKey::Name,
            AttachmentColumn::Size => AttachmentKey::Size,
            AttachmentColumn::Email => AttachmentKey::Subject,
            AttachmentColumn::From => AttachmentKey::Sender,
            AttachmentColumn::Sent => AttachmentKey::Sent,
            AttachmentColumn::Node => AttachmentKey::Node,
            AttachmentColumn::Folder => AttachmentKey::FolderName,
        };
        AttachmentComparator { key, forward: self.ascending }
    }

    /// The order a table's header click asked for.
    pub fn from_comparator(comparator: &AttachmentComparator) -> Option<Self> {
        let paths = [
            (AttachmentColumn::Name, AttachmentKey::Name),
            (AttachmentColumn::Size, AttachmentKey::Size),
            (AttachmentColumn::Email, AttachmentKey::Subject),
            (AttachmentColumn::From, AttachmentKey::Sender),
            (AttachmentColumn::Sent, AttachmentKey::Sent),
            (AttachmentColumn::Node, AttachmentKey::Node),
            (AttachmentColumn::Folder, AttachmentKey::FolderName),
        ];
        let column = paths.iter().find(|(_, key)| *key == comparator.key)?.0;
        Some(AttachmentSort::new(column, comparator.forward))
    }

    /// The rows in this order; rows that compare the same keep theirs (a stable sort, as Swift's is in practice).
    pub fn sorted(&self, rows: &[SavedAttachment]) -> Vec<SavedAttachment> {
        let comparator = self.comparator();
        let standard = order::Standard::new();
        let mut sorted = rows.to_vec();
        sorted.sort_by(|a, b| comparator.compare(a, b, &standard));
        sorted
    }
}

/// A row of `email search`
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MailboxMessage {
    pub id: String,
    pub subject: String,
    #[serde(default)]
    pub from: Option<Person>,
    #[serde(default)]
    pub received: Option<String>,
    pub has_attachments: bool,
    #[serde(default)]
    pub folder: Option<String>,
    pub preview: String,
    #[serde(default)]
    pub conversation_id: Option<String>,
}

/// `email peek <message-id>`: a message of the mailbox read without saving it.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MailboxPeek {
    pub id: String,
    #[serde(default)]
    pub conversation_id: Option<String>,
    pub subject: String,
    #[serde(default)]
    pub from: Option<Person>,
    pub to: Vec<Person>,
    pub cc: Vec<Person>,
    #[serde(default)]
    pub sent: Option<String>,
    #[serde(default)]
    pub received: Option<String>,
    #[serde(default)]
    pub web_link: Option<String>,
    pub attachments: Vec<PeekAttachment>,
    pub text: String,
    pub saved_in: Vec<PeekHolder>,
}

/// `MailboxPeek.Attachment`
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PeekAttachment {
    pub name: String,
    pub size: i64,
    #[serde(default)]
    pub content_type: Option<String>,
}

/// `MailboxPeek.Holder`: a node that already holds a copy of the message.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct PeekHolder {
    pub id: String,
    pub path: String,
    pub title: String,
}
