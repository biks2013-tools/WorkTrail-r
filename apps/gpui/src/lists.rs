//! What the lists of a node's tabs share: the rows that are chosen (one, or several with ⌘ and ⇧), how a row is
//! drawn, its menu (for the row, or for all that are chosen when it is one of them), its keys, and dragging rows
//! onto a folder. What the lists remember (closed folders, the order) is kept in the preferences, never in the tree.

use crate::shell::{RowDo, Shell};
use gpui_kit::component::menu::ContextMenuExt as _;
use gpui_kit::component::menu::PopupMenu;
use gpui_kit::assets::IconName;
use gpui_kit::component::Sizable as _;
use gpui_kit::component::{ActiveTheme as _, h_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use std::cell::RefCell;
use std::collections::HashSet;
use std::collections::BTreeSet;
use std::path::Path;
use std::sync::Arc;
use worktrail_view::memory::ViewMemory;
use worktrail_view::models::*;
use worktrail_view::paste::ClipboardHolds;
use worktrail_view::sheets::DetailTab;

actions!(worktrail, [ListUp, ListDown, ListLeft, ListRight, ListOpen, ListDelete, ListCopy, ListPaste]);

/// Rows of a list while they are dragged: the list they are of, their keys, and what the pointer carries.
#[derive(Clone)]
pub(crate) struct DraggedRows {
    pub list: &'static str,
    pub keys: Vec<String>,
    pub title: String,
}

impl Render for DraggedRows {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        div().px_2().py_1().rounded_md().bg(theme.accent).text_color(theme.accent_foreground).text_sm().child(self.title.clone())
    }
}

/// Which files the Files tab lists.
#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum FilesFilter {
    #[default]
    Everything,
    NotMarked,
    Role(FileRole),
}

impl FilesFilter {
    pub(crate) fn label(self) -> String {
        match self {
            FilesFilter::Everything => "Everything".to_string(),
            FilesFilter::NotMarked => "Not Marked".to_string(),
            FilesFilter::Role(role) => format!("{}s", role.label()),
        }
    }

    pub(crate) fn id(self) -> String {
        match self {
            FilesFilter::Everything => "all".to_string(),
            FilesFilter::NotMarked => "none".to_string(),
            FilesFilter::Role(role) => role.id().to_string(),
        }
    }

    pub(crate) fn takes(self, file: &CaseFile) -> bool {
        match self {
            FilesFilter::Everything => true,
            FilesFilter::NotMarked => file.role.is_none(),
            FilesFilter::Role(role) => file.role == Some(role),
        }
    }
}

/// The lists' own state: what is chosen, and what each list was asked to show.
#[derive(Default)]
pub(crate) struct Lists {
    /// The rows chosen, by their keys, in the order they were chosen in.
    pub chosen: Vec<String>,
    /// A row asked for from elsewhere, to be scrolled into view when it is next drawn; and the list's scrolling.
    pub reveal: Option<String>,
    /// The conversation in the reader: its messages that are open, the one chosen in the list (shown with its card
    /// and scrolled to), and the reader's scrolling.
    pub reader_open: HashSet<String>,
    pub reader_focus: Option<String>,
    pub reader_scroll: ScrollHandle,
    pub reader_scroll_to: std::rc::Rc<std::cell::Cell<bool>>,
    pub reveal_tries: u8,
    pub scroll: ScrollHandle,
    /// Set while drawing when the row to reveal was brought into view.
    pub revealed: std::rc::Rc<std::cell::Cell<bool>>,
    /// Where a ⇧-click starts from.
    pub anchor: Option<String>,
    /// The keys of the rows as they were last drawn, top to bottom: what the arrows and a ⇧-click walk.
    pub listed: RefCell<Arc<Vec<String>>>,
    /// The node and the tab the choice is of: another node or tab starts with none.
    pub of: Option<(String, DetailTab)>,
    /// The node the remembered things below were read for.
    pub memory_of: Option<String>,
    /// Files: as a list of files only, not as the tree of folders.
    pub files_flat: bool,
    pub files_filter: FilesFilter,
    /// Files: the closed folders, by path from the node (`view.files.closed.<node id>`).
    pub files_closed: BTreeSet<String>,
    /// Documents: the closed folders (`view.documents.closed.<node id>`).
    pub documents_closed: BTreeSet<String>,
    /// Documents: the order, when it is not the tool's own (`view.documents.sort`).
    pub documents_sort: Option<DocumentSort>,
    /// Documents: the History row is open (`view.documents.history`).
    pub documents_history: bool,
    /// Documents: what changed since the version before is shown (`documents.changes`), as pages
    /// (`documents.changes.pages`), so high (`view.documents.changes.height`).
    pub changes_on: bool,
    pub changes_pages: bool,
    pub changes_height: f32,
    pub changes: Option<Changes>,
    /// Emails: the conversations that are open (`view.emails.open.<node id>`), the folders of emails and
    /// attachments that are open (`view.mailfolders.open.<node id>`), the order of a conversation's messages
    /// (`view.emails.oldestFirst`), and only the hidden ones (not kept).
    pub emails_open: BTreeSet<String>,
    pub folders_open: BTreeSet<String>,
    pub emails_oldest_first: bool,
    pub only_hidden: bool,
    /// Attachments: the order (`view.attachments.sort`) and the History row open.
    pub attachments_sort: Option<AttachmentSort>,
    pub attachments_history: bool,
    /// Meetings: the newest first (`view.meetings.newestFirst`).
    pub meetings_newest: bool,
}

pub(crate) const FILES_CLOSED: &str = "files.closed";
pub(crate) const DOCUMENTS_CLOSED: &str = "documents.closed";
pub(crate) const DOCUMENTS_SORT: &str = "view.documents.sort";
pub(crate) const DOCUMENTS_HISTORY: &str = "view.documents.history";
pub(crate) const EMAILS_OPEN: &str = "emails.open";
pub(crate) const FOLDERS_OPEN: &str = "mailfolders.open";
pub(crate) const EMAILS_OLDEST: &str = "view.emails.oldestFirst";
pub(crate) const ATTACHMENTS_SORT: &str = "view.attachments.sort";
pub(crate) const CHANGES_ON: &str = "documents.changes";
pub(crate) const CHANGES_PAGES: &str = "documents.changes.pages";
pub(crate) const CHANGES_HEIGHT: &str = "view.documents.changes.height";

/// One row of a list.
pub(crate) struct Row {
    /// The element's id: the list and the row's place in the model's list ("file-3").
    pub id: String,
    pub list: &'static str,
    /// What the row is of, whatever its place: a file's path, an email's node and key.
    pub key: String,
    /// What a reader of the screen is told, and a test reads.
    pub label: String,
    pub name: String,
    pub facts: String,
    pub depth: usize,
    pub dim: bool,
    /// Before the name: a folder's chevron.
    pub lead: Option<&'static str>,
    /// The menu: a title and what it asks; an empty title is a line.
    pub menu: Vec<(String, String)>,
    /// A click on what stands before the name (a folder's chevron), or on a row that cannot be chosen, asks "toggle".
    pub toggle: bool,
    /// Rows dragged onto it go into it (a folder).
    pub takes: bool,
    /// It can be chosen and dragged (a folder of documents cannot).
    pub selectable: bool,
    /// Marks after the name, as icons with what they mean (a note, an invitation, a document…) and a number when
    /// there is one (attachments).
    pub badges: Vec<(IconName, &'static str, Option<usize>)>,
    /// A word in the row that goes somewhere when clicked (an attachment's email): what it says and what it asks.
    pub link: Option<(String, String)>,
}

impl Row {
    pub(crate) fn new(list: &'static str, ix: usize, key: impl Into<String>, name: impl Into<String>) -> Row {
        let name = name.into();
        Row { id: format!("{list}-{ix}"), list, key: key.into(), label: name.clone(), name, facts: String::new(), depth: 0, dim: false, badges: Vec::new(), link: None, lead: None, menu: Vec::new(), toggle: false, takes: false, selectable: true }
    }
}

/// A menu written with fixed words, as most are.
pub(crate) fn menu(items: &[(&str, &str)]) -> Vec<(String, String)> {
    items.iter().map(|(title, what)| (title.to_string(), what.to_string())).collect()
}

/// What the Changes panel of a document shows: what changed since the version before it.
pub(crate) struct Changes {
    /// The document it was asked for, by its file.
    pub of: String,
    /// The comparison as a whole: the parts and their states.
    pub answer: Option<Result<VersionChanges, String>>,
    /// The step in view, among `VersionChanges::steps`, or the part or pair the user chose.
    pub step: Option<Step>,
    /// The text (or the pictures) of the step in view.
    pub part: Option<Result<VersionChanges, String>>,
}


impl Shell {
    /// Reads what the lists remember of the node on screen, when another node came; and lets go of a choice that
    /// was of another node or tab.
    pub(crate) fn sync_lists(&mut self, cx: &mut Context<Self>) {
        let node = self.view.detail.as_ref().map(|detail| detail.id.clone());
        let memory = ViewMemory::new(cx.global::<crate::keys::Keys>().store.clone());
        if self.lists.memory_of != node {
            self.lists.memory_of = node.clone();
            let scope = node.clone().unwrap_or_default();
            self.lists.files_closed = memory.set(&ViewMemory::<Arc<dyn worktrail_view::memory::Store>>::key(FILES_CLOSED, &scope));
            self.lists.documents_closed = memory.set(&ViewMemory::<Arc<dyn worktrail_view::memory::Store>>::key(DOCUMENTS_CLOSED, &scope));
            self.lists.documents_sort = DocumentSort::from_text(memory.text(DOCUMENTS_SORT).as_deref());
            self.lists.documents_history = memory.flag(DOCUMENTS_HISTORY);
            self.lists.emails_open = memory.set(&ViewMemory::<Arc<dyn worktrail_view::memory::Store>>::key(EMAILS_OPEN, &scope));
            self.lists.folders_open = memory.set(&ViewMemory::<Arc<dyn worktrail_view::memory::Store>>::key(FOLDERS_OPEN, &scope));
            self.lists.emails_oldest_first = memory.flag(EMAILS_OLDEST);
            self.lists.only_hidden = false;
            self.lists.attachments_sort = AttachmentSort::from_text(memory.text(ATTACHMENTS_SORT).as_deref());
            self.lists.attachments_history = false;
            self.lists.meetings_newest = crate::mailtab::flag_on(cx, MeetingOrder::KEY);
            self.lists.changes_on = memory.flag(CHANGES_ON);
            self.lists.changes_pages = memory.flag(CHANGES_PAGES);
            self.lists.changes_height = memory.text(CHANGES_HEIGHT).and_then(|text| text.parse().ok()).unwrap_or(280.);
        }
        let of = node.map(|node| (node, self.view.tab));
        if self.lists.of != of {
            self.lists.of = of;
            self.lists.chosen.clear();
            self.lists.anchor = None;
        }
        // A file another tab asked to be shown among the files: it is chosen, with the folders above it open.
        if self.view.tab == DetailTab::Files
            && let Some(wanted) = self.view.file_to_show.clone()
            && let Some(file) = self.view.files.iter().find(|file| file.file == wanted).cloned()
        {
            let parts: Vec<&str> = file.path.split('/').collect();
            for depth in 1..parts.len() {
                self.lists.files_closed.remove(&parts[..depth].join("/"));
            }
            self.lists.files_filter = FilesFilter::Everything;
            if file.is_hidden() && !self.model.show_hidden() {
                self.run(|model| model.set_show_hidden(true));
            }
            self.lists.chosen = vec![file.file.clone()];
            self.lists.anchor = Some(file.file.clone());
            self.lists.reveal = Some(file.file.clone());
            // Once: the model hears of it a moment later.
            self.view.file_to_show = None;
            self.run(|model| model.shown_asked());
            self.show_chosen(cx);
        }
        // An email another tab asked to be shown: its folder and its conversation open, and it is chosen.
        if self.view.tab == DetailTab::Emails
            && let Some(wanted) = self.view.email_to_show.clone()
            && let Some(email) = self.view.emails.iter().find(|email| email.id() == wanted).cloned()
        {
            self.view.email_to_show = None;
            if email.is_hidden() && !self.model.show_hidden() {
                self.run(|model| model.set_show_hidden(true));
            }
            self.lists.only_hidden = false;
            if let Some(folder) = &email.mail_folder {
                self.lists.folders_open.insert(folder.clone());
            }
            if let Some((folder, thread)) = self.conversations().into_iter().find(|(_, thread)| thread.messages.len() > 1 && thread.messages.iter().any(|message| message.id() == wanted)) {
                self.lists.emails_open.insert(format!("c|{folder}|{}", thread.id));
            }
            self.lists.chosen = vec![wanted.clone()];
            self.lists.reveal = Some(wanted.clone());
            self.lists.anchor = Some(wanted);
            self.run(|model| model.shown_asked());
            self.show_chosen(cx);
        }
        // An attachment asked for from Documents: its folder, or History, opens and it is chosen.
        if self.view.tab == DetailTab::Attachments
            && let Some(wanted) = self.view.attachment_to_show.clone()
            && let Some(attachment) = self.view.attachments.iter().find(|attachment| attachment.file == wanted).cloned()
        {
            self.view.attachment_to_show = None;
            if attachment.is_archived() {
                self.lists.attachments_history = true;
            } else if !attachment.folder_name().is_empty() {
                self.lists.folders_open.insert(attachment.folder_name().to_string());
            }
            self.lists.chosen = vec![wanted.clone()];
            self.lists.reveal = Some(wanted.clone());
            self.lists.anchor = Some(wanted);
            self.run(|model| model.shown_asked());
            self.show_chosen(cx);
        }
        // A document just made: chosen once it is listed.
        let soon = self.choose_soon.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).clone();
        if let Some(file) = soon
            && self.view.tab == DetailTab::Documents
            && self.view.documents.iter().any(|document| document.file == file)
        {
            *self.choose_soon.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = None;
            self.lists.chosen = vec![file.clone()];
            self.lists.anchor = Some(file.clone());
            self.lists.reveal = Some(file);
            self.show_chosen(cx);
        }
        // What left its list is no longer chosen.
        let here: Option<Vec<&str>> = match self.view.tab {
            DetailTab::Files => Some(self.view.files.iter().map(|file| file.file.as_str()).collect()),
            DetailTab::Documents => Some(self.view.documents.iter().map(|document| document.file.as_str()).collect()),
            DetailTab::Attachments => Some(self.view.attachments.iter().map(|attachment| attachment.file.as_str()).collect()),
            _ => None,
        };
        let emails: Vec<String> = if self.view.tab == DetailTab::Emails { self.view.emails.iter().map(|email| email.id()).collect() } else { Vec::new() };
        let here = if self.view.tab == DetailTab::Emails { Some(emails.iter().map(String::as_str).collect()) } else { here };
        if let Some(here) = here {
            let before = self.lists.chosen.len();
            // A conversation is chosen by its own key, not by an email's.
            self.lists.chosen.retain(|key| key.starts_with("c|") || here.contains(&key.as_str()));
            if self.lists.chosen.len() != before && self.lists.chosen.len() != 1 {
                self.shown = None;
            }
        }
    }

    pub(crate) fn remember_set(&self, what: &str, set: &BTreeSet<String>, cx: &App) {
        let scope = self.view.detail.as_ref().map(|detail| detail.id.clone()).unwrap_or_default();
        let _ = ViewMemory::new(cx.global::<crate::keys::Keys>().store.clone()).save_set(set, &ViewMemory::<Arc<dyn worktrail_view::memory::Store>>::key(what, &scope));
    }

    /// A click on a row: alone it chooses the row; with ⌘ it adds the row or takes it out; with ⇧ it chooses all
    /// from where the last click was.
    pub(crate) fn pick(&mut self, key: &str, modifiers: &Modifiers, cx: &mut Context<Self>) {
        let listed = self.lists.listed.borrow().clone();
        if modifiers.shift
            && let Some(anchor) = self.lists.anchor.clone()
            && let (Some(from), Some(to)) = (listed.iter().position(|one| one == &anchor), listed.iter().position(|one| one == key))
        {
            let (low, high) = if from <= to { (from, to) } else { (to, from) };
            self.lists.chosen = listed[low..=high].to_vec();
        } else if modifiers.platform {
            match self.lists.chosen.iter().position(|one| one == key) {
                Some(at) => {
                    self.lists.chosen.remove(at);
                }
                None => self.lists.chosen.push(key.to_string()),
            }
            self.lists.anchor = Some(key.to_string());
        } else {
            self.lists.chosen = vec![key.to_string()];
            self.lists.anchor = Some(key.to_string());
        }
        self.show_chosen(cx);
    }

    /// The rows something asked of a row is done to: all that are chosen when the row is one of them, else the row.
    pub(crate) fn targets(&self, key: &str) -> Vec<String> {
        if self.lists.chosen.len() > 1 && self.lists.chosen.iter().any(|one| one == key) { self.lists.chosen.clone() } else { vec![key.to_string()] }
    }

    /// How many rows a row's menu speaks of.
    pub(crate) fn many(&self, key: &str) -> usize {
        self.targets(key).len()
    }

    /// Shows the one row that is chosen beside the list; with none or several, nothing of one row is shown.
    pub(crate) fn show_chosen(&mut self, cx: &mut Context<Self>) {
        let one = match self.lists.chosen.as_slice() {
            [one] => one.clone(),
            _ => {
                self.shown = None;
                self.shown_email = None;
                if self.view.tab == DetailTab::Emails {
                    self.tell_mail_selection();
                }
                cx.notify();
                return;
            }
        };
        match self.view.tab {
            DetailTab::Files => match self.view.files.iter().find(|file| file.file == one).cloned() {
                Some(file) if !file.is_folder() => self.show_file(file.name.clone(), file.file.clone(), cx),
                _ => self.shown = None,
            },
            DetailTab::Documents => {
                if let Some(document) = self.view.documents.iter().find(|document| document.file == one).cloned() {
                    self.show_file(document.name.clone(), document.file.clone(), cx);
                }
            }
            DetailTab::Attachments => {
                if let Some(attachment) = self.view.attachments.iter().find(|attachment| attachment.file == one).cloned() {
                    self.show_file(attachment.name.clone(), attachment.file.clone(), cx);
                }
            }
            DetailTab::Emails => {
                let thread = self.conversations().into_iter().map(|(_, thread)| thread).find(|thread| thread.messages.len() > 1 && thread.messages.iter().any(|message| message.id() == one));
                match self.view.emails.iter().find(|email| email.id() == one).cloned() {
                    // A message of a conversation: the conversation is read, this message open and scrolled to.
                    Some(_) if thread.is_some() => {
                        self.shown = None;
                        self.shown_email = None;
                        self.lists.reader_open = std::iter::once(one.clone()).collect();
                        self.lists.reader_focus = Some(one);
                        self.lists.reader_scroll_to.set(true);
                    }
                    Some(email) => {
                        self.show_file(email.subject.clone(), Path::new(&email.folder).join(&email.body).to_string_lossy().into_owned(), cx);
                        self.shown_email = Some(one);
                    }
                    // A conversation: all its messages are read, open.
                    None => {
                        self.shown = None;
                        self.shown_email = None;
                        self.lists.reader_focus = None;
                        self.lists.reader_open = self.messages_of(&one).iter().map(|message| message.id()).collect();
                        self.lists.reader_scroll.set_offset(point(px(0.), px(0.)));
                    }
                }
                self.tell_mail_selection();
            }
            DetailTab::Meetings => {
                if let Some(meeting) = self.view.meetings.iter().find(|meeting| format!("{}|{}", meeting.node, meeting.folder) == one).cloned()
                    && let Some(transcript) = meeting.transcript.clone()
                {
                    self.show_file(meeting.title.clone().unwrap_or_else(|| meeting.folder.clone()), transcript, cx);
                }
            }
            _ => {}
        }
        cx.notify();
    }

    /// Draws a row. A click chooses it; its menu asks `RowDo` of its list and key.
    pub(crate) fn row(&self, row: Row, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme();
        let chosen = row.selectable && self.lists.chosen.iter().any(|one| one == &row.key);
        let (list, key) = (row.list, row.key.clone());
        let many = self.many(&row.key);
        let carried = if chosen && many > 1 { self.lists.chosen.clone() } else { vec![row.key.clone()] };
        let title = if carried.len() > 1 { format!("{} items", carried.len()) } else { row.name.clone() };
        let line = h_flex()
            .id(SharedString::from(row.id.clone()))
            .test_support()
            .aria_label(row.label.clone())
            .pl(px(12. + 14. * row.depth as f32))
            .pr_3()
            .h(px(28.))
            .gap_2()
            .border_b_1()
            .border_color(theme.border)
            .when(chosen, |line| line.bg(theme.accent))
            .when(row.dim, |line| line.opacity(0.55))
            // The row asked for from elsewhere is scrolled into view once it is laid out.
            .when(self.lists.reveal.as_deref() == Some(row.key.as_str()), |line| {
                let (scroll, done) = (self.lists.scroll.clone(), self.lists.revealed.clone());
                line.relative().child(canvas(move |bounds, _, _| bring_into_view(&scroll, bounds, &done), |_, _, _, _| {}).absolute().top_0().left_0().size_full())
            })
            .children(row.lead.map(|lead| {
                let (toggle, key) = (row.toggle, row.key.clone());
                div().id(SharedString::from(format!("{}-toggle", row.id))).test_support().aria_label(if lead == "▸" { "closed" } else { "open" }).flex_none().w(px(14.)).text_xs().children(match lead {
                    "▸" => Some(crate::icons::icon(IconName::ChevronRight).xsmall()),
                    "▾" => Some(crate::icons::icon(IconName::ChevronDown).xsmall()),
                    _ => None,
                }).when(toggle, |lead| {
                    lead.on_click(cx.listener(move |this, _, _, cx| {
                        cx.stop_propagation();
                        this.row_do(&RowDo { row: list.into(), key: key.clone().into(), what: "toggle".into() }, cx);
                    }))
                })
            }))
            .children(icon_of(&row).map(|name| crate::icons::icon(name).text_color(theme.muted_foreground)))
            .child(div().flex_1().min_w(px(80.)).truncate().child(row.name.clone()))
            .children(row.badges.iter().enumerate().map(|(n, (icon, said, count))| {
                h_flex()
                    .id(SharedString::from(format!("{}-badge-{n}", row.id)))
                    .test_support()
                    .aria_label(said.to_string())
                    .flex_none()
                    .gap(px(2.))
                    .text_xs()
                    .text_color(theme.muted_foreground)
                    .child(crate::icons::icon(*icon).xsmall())
                    .children(count.map(|count| count.to_string()))
            }))
            // The facts give way before the name does: a row never runs past its list.
            .child(div().flex_shrink(1.).min_w_0().truncate().text_xs().text_color(theme.muted_foreground).child(row.facts.clone()))
            .children(row.link.clone().map(|(said, what)| {
                // At the row's end, always seen: an icon that goes there; what it goes to is its hint.
                let (key, list) = (row.key.clone(), list);
                div()
                    .id(SharedString::from(format!("{}-link", row.id)))
                    .test_support()
                    .aria_label(said.clone())
                    .flex_none()
                    .cursor_pointer()
                    .text_color(theme.primary)
                    .child(crate::icons::icon(IconName::Mail).xsmall())
                    .tooltip(move |window, cx| gpui_kit::component::tooltip::Tooltip::new(said.clone()).build(window, cx))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        cx.stop_propagation();
                        this.row_do(&RowDo { row: list.into(), key: key.clone().into(), what: what.clone().into() }, cx);
                    }))
            }));
        let line = if row.selectable {
            line.on_click(cx.listener({
                let key = key.clone();
                move |this, event: &ClickEvent, window, cx| {
                    // The keys go with the click: Return after it is not the Explorer's.
                    window.focus(&this.detail_focus, cx);
                    // A double click: its first click chose the row; the second opens a file in its program, or opens or
                    // closes a conversation (one click only chooses it, the chevron opens it).
                    if event.click_count() >= 2 {
                        let what = match list {
                            "file" | "document" | "attachment" => "open",
                            "conversation" => "toggle",
                            _ => return,
                        };
                        this.row_do(&RowDo { row: list.into(), key: key.clone().into(), what: what.into() }, cx);
                        return;
                    }
                    this.pick(&key, &event.modifiers(), cx);
                }
            }))
            .on_drag(DraggedRows { list, keys: carried, title }, |dragged, _, _, cx| cx.new(|_| dragged.clone()))
        } else if row.toggle {
            line.on_click(cx.listener({
                let key = key.clone();
                // A folder opens or closes on a click; a second click of a double click does not undo it.
                move |this, event: &ClickEvent, _, cx| {
                    if event.click_count() < 2 {
                        this.row_do(&RowDo { row: list.into(), key: key.clone().into(), what: "toggle".into() }, cx)
                    }
                }
            }))
        } else {
            line
        };
        let line = if row.takes {
            line.drag_over::<DraggedRows>(|line, _, _, cx| line.bg(cx.theme().accent)).on_drop(cx.listener({
                let key = key.clone();
                move |this, dragged: &DraggedRows, _, cx| this.dropped(dragged, list, &key, cx)
            }))
        } else {
            line
        };
        line.context_menu({
            let (list, key, items) = (SharedString::from(list), SharedString::from(key), row.menu);
            move |menu, window, cx| menu_of(menu, &items, &list, &key, window, cx)
        })
        .into_any_element()
    }

    /// Rows were dropped on a folder: files go into a folder of the node, documents into a folder of documents.
    fn dropped(&mut self, dragged: &DraggedRows, list: &'static str, onto: &str, cx: &mut Context<Self>) {
        match (dragged.list, list) {
            ("file", "file") => {
                let Some(folder) = self.view.files.iter().find(|file| file.file == onto && file.is_folder()).map(|file| file.path.clone()) else { return };
                let paths: Vec<String> = self.view.files.iter().filter(|file| dragged.keys.contains(&file.file) && file.path != folder).map(|file| file.path.clone()).collect();
                if paths.is_empty() {
                    return;
                }
                // The folder opens for what came into it.
                if self.lists.files_closed.remove(&folder) {
                    self.remember_set(FILES_CLOSED, &self.lists.files_closed, cx);
                }
                self.run(move |model| {
                    model.move_files(&paths, &folder);
                });
            }
            ("email" | "conversation", "mailfolder") => {
                let mut emails: Vec<SavedEmail> = Vec::new();
                for key in &dragged.keys {
                    emails.extend(self.email_targets_of(key));
                }
                let folder = onto.to_string();
                if !emails.is_empty() {
                    self.run(move |model| {
                        model.move_emails(&emails, Some(&folder));
                    });
                }
            }
            ("attachment", "mailfolder") => {
                let (files, folder) = (dragged.keys.clone(), onto.to_string());
                self.run(move |model| {
                    model.move_attachments(&files, &worktrail_view::workspace::AttachmentTarget::Folder(folder));
                });
            }
            ("document", "folder") => {
                let documents: Vec<SavedDocument> = self.view.documents.iter().filter(|document| dragged.keys.contains(&document.file)).cloned().collect();
                let folder = onto.to_string();
                if !documents.is_empty() {
                    self.run(move |model| {
                        model.move_documents(&documents, Some(&folder));
                    });
                }
            }
            _ => {}
        }
    }

    /// The arrows: up and down choose the row before or after the last chosen one.
    pub(crate) fn list_step(&mut self, by: i64, cx: &mut Context<Self>) {
        let listed = self.lists.listed.borrow().clone();
        if listed.is_empty() {
            return;
        }
        let now = self.lists.chosen.last().and_then(|key| listed.iter().position(|one| one == key));
        let next = match now {
            Some(at) => (at as i64 + by).clamp(0, listed.len() as i64 - 1) as usize,
            None if by > 0 => 0,
            None => listed.len() - 1,
        };
        self.lists.chosen = vec![listed[next].clone()];
        self.lists.anchor = Some(listed[next].clone());
        self.show_chosen(cx);
    }

    /// A key of the list in use, for the rows that are chosen: Return renames the one, ⌫ asks to move them to the
    /// trash, ⌘C copies their paths.
    pub(crate) fn list_key(&mut self, what: &str, cx: &mut Context<Self>) {
        if self.asking.is_some() || self.form.is_some() {
            return;
        }
        let list = match self.view.tab {
            DetailTab::Files => "file",
            DetailTab::Documents if what != "copy-path" => "document",
            DetailTab::Attachments if what == "trash" => "attachment",
            // Return on an attachment opens it (its primary act, as in the Swift app).
            DetailTab::Attachments if what == "rename" => {
                if let [one] = self.lists.chosen.as_slice() {
                    let key = one.clone();
                    self.row_do(&RowDo { row: "attachment".into(), key: key.into(), what: "open".into() }, cx);
                }
                return;
            }
            DetailTab::Emails if what == "trash" => "email",
            _ => return,
        };
        let Some(key) = self.lists.chosen.last().cloned() else { return };
        if what == "rename" && self.lists.chosen.len() != 1 {
            return;
        }
        // Only a document kept among the documents has a name of its own to change.
        if what == "rename" && list == "document" && self.view.documents.iter().any(|document| document.file == key && (document.is_own_file() || document.is_attachment())) {
            return;
        }
        self.row_do(&RowDo { row: list.into(), key: key.into(), what: what.to_string().into() }, cx);
    }

    /// ← closes the chosen folder, or goes to the folder a file is in; → opens it. In the tree of files only.
    pub(crate) fn list_fold(&mut self, close: bool, cx: &mut Context<Self>) {
        if self.view.tab != DetailTab::Files || self.lists.files_flat {
            return;
        }
        let [one] = self.lists.chosen.as_slice() else { return };
        let Some(file) = self.view.files.iter().find(|file| &file.file == one).cloned() else { return };
        let closed = self.lists.files_closed.contains(&file.path);
        if file.is_folder() && close != closed {
            if close {
                self.lists.files_closed.insert(file.path.clone());
            } else {
                self.lists.files_closed.remove(&file.path);
            }
            self.remember_set(FILES_CLOSED, &self.lists.files_closed, cx);
        } else if close
            && let Some(parent) = self.view.files.iter().find(|one| one.is_folder() && one.path == file.parent())
        {
            self.lists.chosen = vec![parent.file.clone()];
            self.lists.anchor = Some(parent.file.clone());
            self.show_chosen(cx);
        }
        cx.notify();
    }

    /// What the clipboard holds, as the tool's paste takes it: files, a picture as PNG, text.
    pub(crate) fn clipboard(cx: &App) -> ClipboardHolds {
        let mut holds = ClipboardHolds { files: Vec::new(), png: None, text: None };
        let Some(item) = cx.read_from_clipboard() else { return holds };
        for entry in item.entries() {
            match entry {
                ClipboardEntry::ExternalPaths(paths) => holds.files.extend(paths.paths().iter().cloned()),
                ClipboardEntry::Image(image) if image.format == ImageFormat::Png && holds.png.is_none() => holds.png = Some(image.bytes.clone()),
                ClipboardEntry::String(text) if holds.text.is_none() => holds.text = Some(text.text().to_string()),
                _ => {}
            }
        }
        holds
    }

    /// Pastes what the clipboard holds into the list in use: the files of the node (in the chosen folder, or the
    /// chosen file's), or its documents (in the folder of the chosen document that is kept there).
    pub(crate) fn paste_here(&mut self, into: Option<String>, cx: &mut Context<Self>) {
        let holds = Self::clipboard(cx);
        let temporary = std::env::temp_dir().join(format!("worktrail-paste-{}-{}", std::process::id(), jiff::Timestamp::now().as_millisecond()));
        let zone = jiff::tz::TimeZone::system();
        match self.view.tab {
            DetailTab::Files => {
                let folder = into.unwrap_or_else(|| match self.lists.chosen.as_slice() {
                    [one] => self.view.files.iter().find(|file| &file.file == one).map(|file| if file.is_folder() { file.path.clone() } else { file.parent() }).unwrap_or_default(),
                    _ => String::new(),
                });
                self.run(move |model| {
                    model.paste_into_files(&folder, &holds, &temporary, jiff::Timestamp::now(), &zone);
                });
            }
            DetailTab::Documents => {
                let Some(node) = self.view.detail.as_ref().map(|detail| detail.path.clone()) else { return };
                let folder = into.unwrap_or_else(|| match self.lists.chosen.as_slice() {
                    [one] => self.view.documents.iter().find(|document| &document.file == one && !document.is_own_file() && !document.is_attachment()).map(|document| document.in_folder().to_string()).unwrap_or_default(),
                    _ => String::new(),
                });
                self.run(move |model| {
                    model.paste_into_documents(&node, &folder, &holds, &temporary, jiff::Timestamp::now(), &zone);
                });
            }
            _ => {}
        }
    }
}

/// Scrolls the list so that a row's bounds are inside what is seen, with a little room; nothing when they are.
fn bring_into_view(scroll: &ScrollHandle, row: Bounds<Pixels>, done: &std::cell::Cell<bool>) {
    let seen = scroll.bounds();
    if seen.size.height <= px(0.) {
        return;
    }
    let room = px(24.);
    let offset = scroll.offset();
    if row.bottom() > seen.bottom() {
        scroll.set_offset(point(offset.x, offset.y - (row.bottom() - seen.bottom()) - room));
    } else if row.top() < seen.top() {
        scroll.set_offset(point(offset.x, offset.y + (seen.top() - row.top()) + room));
    }
    done.set(true);
}

/// A row's menu from its items. An item whose title has tabs ("Move To\t“Folder”") is in a submenu of each part before
/// the last, as the Swift app's "Move To ▸ …"; the items of one submenu stand together in the list.
pub(crate) fn menu_of(menu: PopupMenu, items: &[(String, String)], list: &SharedString, key: &SharedString, window: &mut Window, cx: &mut Context<PopupMenu>) -> PopupMenu {
    let mut menu = menu;
    let mut done: Vec<String> = Vec::new();
    for (label, what) in items {
        if label.is_empty() {
            menu = menu.separator();
            continue;
        }
        match label.split_once('\t') {
            None => menu = menu.menu(label.clone(), Box::new(RowDo { row: list.clone(), key: key.clone(), what: what.clone().into() })),
            Some((group, _)) if done.iter().any(|one| one == group) => {}
            Some((group, _)) => {
                done.push(group.to_string());
                let inner: Vec<(String, String)> = items.iter().filter_map(|(label, what)| label.split_once('\t').filter(|(of, _)| *of == group).map(|(_, rest)| (rest.to_string(), what.clone()))).collect();
                let (list, key) = (list.clone(), key.clone());
                menu = menu.submenu(group.to_string(), window, cx, move |menu, window, cx| menu_of(menu, &inner, &list, &key, window, cx));
            }
        }
    }
    menu
}

/// The icon before a row's name, by what the row is (the Swift app's symbols, as Lucide has them).
fn icon_of(row: &Row) -> Option<IconName> {
    let folder = matches!(row.lead, Some("▸" | "▾"));
    Some(match row.list {
        "file" if folder => IconName::Folder,
        "file" | "document" => crate::icons::of_file(&row.name),
        "folder" | "mailfolder" => IconName::Folder,
        "conversation" => IconName::MessageSquare,
        "email" => IconName::Mail,
        "attachment" => IconName::Paperclip,
        "meeting" => IconName::Calendar,
        _ => return None,
    })
}
