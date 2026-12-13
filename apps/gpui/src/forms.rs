//! The sheets of a main window: a form in front of everything, made for the `ActiveSheet` of the window's model, or
//! for a name the window itself asks for (`Local`: a file's or a document's new name, a new folder, a new document).
//! Return does what the form is for, Escape closes it, whatever field has the keys.

use std::sync::{Arc, Mutex};
use crate::shell::Shell;
use gpui_kit::component::button::*;
use gpui_kit::component::input::*;
use gpui_kit::component::input::InputEvent;
use gpui_kit::component::{Disableable as _, ActiveTheme as _, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use worktrail_view::explorer::all_nodes;
use worktrail_view::memory::ViewMemory;
use worktrail_view::models::AvailableMeeting;
use worktrail_view::models::*;
use worktrail_view::sheets::{ActiveSheet, MailFolderEdit, MailFolderMode};

/// A name the window asks for by itself; the model has no sheet for these (in the Swift app they are alerts).
#[derive(Clone, PartialEq, Debug)]
pub enum Local {
    RenameFile(CaseFile),
    /// A new folder among the node's files, inside one of them ("": the node's own folder).
    NewFolder { inside: String },
    RenameDocument(SavedDocument),
    NewDocumentFolder { node: String, inside: String },
    RenameDocumentFolder(DocumentFolder),
    /// An empty Office document: `kind` is its extension.
    NewDocument { node: String, kind: &'static str },
    /// The folder of the mailbox that gathers a node's emails: `node` is the node's id, `current` what it has now.
    MailboxFolder { node: String, current: Option<String> },
    /// What `email gather` would move into the node's mailbox folder.
    Gather(GatherAnswer),
    /// What `email collect` found in the node's mailbox folder and not in the node.
    Collect(CollectAnswer),
    /// Something only said: both of its buttons close it.
    Notice { title: String, message: String },
    /// The disclaimers found in saved emails, to be cut out of their text.
    Disclaimers(crate::clean::Disclaimers),
}

impl Local {
    fn title(&self) -> String {
        match self {
            Local::MailboxFolder { .. } => "Mailbox folder of this node".to_string(),
            // Written when the sheet is drawn: they follow the ticks.
            Local::Gather(_) | Local::Collect(_) | Local::Disclaimers(_) => String::new(),
            Local::Notice { title, .. } => title.clone(),
            Local::RenameFile(file) => format!("Rename “{}”", file.name),
            Local::NewFolder { inside } if inside.is_empty() => "New folder".to_string(),
            Local::NewFolder { inside } | Local::NewDocumentFolder { inside, .. } if !inside.is_empty() => format!("New folder in “{inside}”"),
            Local::NewFolder { .. } | Local::NewDocumentFolder { .. } => "New folder of documents".to_string(),
            Local::RenameDocument(document) => format!("Rename “{}” (its extension stays)", document.name),
            Local::RenameDocumentFolder(folder) => format!("Rename the folder “{}”", folder.name),
            Local::NewDocument { kind, .. } => match *kind {
                "docx" => "New Word document".to_string(),
                "xlsx" => "New Excel workbook".to_string(),
                _ => "New PowerPoint presentation".to_string(),
            },
        }
    }

    fn yes(&self) -> &'static str {
        match self {
            Local::MailboxFolder { .. } => "Choose",
            Local::Gather(_) => "Move All",
            Local::Collect(_) => "Save",
            Local::Disclaimers(_) => "Remove",
            Local::Notice { .. } => "OK",
            Local::RenameFile(_) | Local::RenameDocument(_) | Local::RenameDocumentFolder(_) => "Rename",
            _ => "Create",
        }
    }

    /// What the field holds at first.
    fn start(&self) -> String {
        match self {
            Local::RenameFile(file) => file.name.clone(),
            Local::RenameDocument(document) => document.name.rsplit_once('.').map_or(document.name.clone(), |(stem, _)| stem.to_string()),
            Local::RenameDocumentFolder(folder) => folder.name.clone(),
            _ => String::new(),
        }
    }
}

/// What a form was made for.
#[derive(Clone, PartialEq)]
#[allow(clippy::large_enum_variant)]
pub(crate) enum Asked {
    Sheet(ActiveSheet),
    Local(Local),
}

pub(crate) struct Form {
    /// What it was made for: another sheet of the model, or another name asked for, makes another form.
    pub(crate) sheet: Asked,
    pub(crate) text: Entity<InputState>,
    /// The text of a note, which can have several lines: Return is a new line there and ⌘Return keeps the note.
    pub(crate) lines: Option<Entity<TextareaState>>,
    /// The mailbox's folders to choose a node's from.
    pub(crate) mailbox: Option<Mailbox>,
    /// The review of older attachments: the ones ticked to go to History (their files), and whether the others are
    /// recorded as current, not to be proposed again.
    pub(crate) review: Option<(Vec<String>, bool)>,
    /// The documents ticked to go with the email (their files), in the sheet that sends documents.
    pub(crate) mailing: Option<Vec<String>>,
    /// What is ticked in a sheet that lists things to tick (the emails to move, by their keys).
    pub(crate) picked: Vec<String>,
    /// Disclaimers: what is shown in full ("lines:<group>", "emails:<group>", "email:<id>"), and whether they are
    /// listed by email.
    pub(crate) opened: Vec<String>,
    pub(crate) by_email: bool,
    /// The recordings to choose from, in the sheet that links meetings.
    pub(crate) linking: Option<Linking>,
    /// The folders to tick, in the sheet that says which folders are in the tree.
    pub(crate) folders: Option<Entity<crate::adopt::FoldersSheet>>,
    /// The tool refused a part of what the folders sheet decided: its list is read again when the window is next drawn.
    pub(crate) folders_stale: Arc<std::sync::atomic::AtomicBool>,
    /// Where the keys rest in a sheet that draws no field (what a comparison found, a sheet not built yet), so that
    /// Return and Escape reach the window.
    pub(crate) keys: Option<FocusHandle>,
    /// The prompts of the node, in its settings sheet.
    pub(crate) prompts: Option<Entity<crate::prompts::PromptsEditor>>,
    pub(crate) extra: Entity<InputState>,
    pub(crate) filter: Entity<InputState>,
    pub(crate) kind: NodeKind,
    /// The node chosen in the list of nodes (`Some("")`: the top level).
    pub(crate) target: Option<String>,
    /// Its work is being done: a second Return (a field and the window can both hear one) does nothing.
    busy: std::sync::Arc<std::sync::atomic::AtomicBool>,
    /// The work of a form the window asked for by itself was done: the form goes.
    done: std::sync::Arc<std::sync::atomic::AtomicBool>,
    _heard: Vec<Subscription>,
}

/// What a form shows: its title, the names of its fields (none: not shown), whether it lists nodes, its button.
struct Shape {
    title: String,
    text: Option<&'static str>,
    extra: Option<&'static str>,
    kinds: bool,
    nodes: bool,
    top_level: bool,
    yes: &'static str,
    body: Option<String>,
}

fn shape(asked: &Asked) -> Shape {
    let plain = |title: String, yes| Shape { title, text: None, extra: None, kinds: false, nodes: false, top_level: false, yes, body: None };
    let sheet = match asked {
        Asked::Local(local @ (Local::MailboxFolder { .. } | Local::Gather(_) | Local::Collect(_) | Local::Disclaimers(_))) => return plain(local.title(), local.yes()),
        Asked::Local(local @ Local::Notice { message, .. }) => return Shape { body: Some(message.clone()), ..plain(local.title(), local.yes()) },
        Asked::Local(local) => return Shape { text: Some("Name"), ..plain(local.title(), local.yes()) },
        Asked::Sheet(sheet) => sheet,
    };
    match sheet {
        ActiveSheet::NewNode { parent: Some(parent) } => Shape { text: Some("Title"), extra: Some("Status (optional)"), kinds: true, ..plain(format!("New node in “{}”", parent.title), "Create") },
        ActiveSheet::NewNode { parent: None } => Shape { text: Some("Title"), extra: Some("Status (optional)"), kinds: true, ..plain("New project collection".to_string(), "Create") },
        ActiveSheet::Rename(item) => Shape { text: Some("Title"), ..plain(format!("Rename “{}”", item.title), "Rename") },
        ActiveSheet::Move(item) => Shape { nodes: true, top_level: true, ..plain(format!("Move “{}”", item.title), "Move") },
        ActiveSheet::AddReference => Shape { nodes: true, extra: Some("Note (optional)"), ..plain("Add a reference to…".to_string(), "Add Reference") },
        ActiveSheet::MailFolder(edit) => match &edit.mode {
            MailFolderMode::New => Shape { text: Some("Name"), ..plain("New Folder".to_string(), if edit.emails.is_empty() && edit.files.is_empty() { "Create" } else { "Create and Move" }) },
            MailFolderMode::Rename(name) => Shape { text: Some("Name"), ..plain(format!("Rename “{name}”"), "Rename") },
            MailFolderMode::Remove(folder) => Shape { body: Some(format!("Its {} email(s) and {} attachment(s) stay in the node, in no folder. Nothing is deleted.", folder.emails, folder.attachments)), ..plain(format!("Remove the Folder “{}”?", folder.name), "Remove") },
        },
        ActiveSheet::Note(edit) => Shape { text: Some("Note"), ..plain(format!("Note on “{}”", edit.title), "Save") },
        // A project collection is a node of the top level: its path is one name.
        ActiveSheet::ProjectSettings(item) => Shape { body: Some(item.folder.clone().unwrap_or_else(|| item.path.clone())), ..plain(format!("{} “{}”", if item.path.contains('/') { "Project Settings:" } else { "Project Collection Settings:" }, item.title), "Done") },
        ActiveSheet::Adopt => plain("Which folders are in the tree".to_string(), "Add to Tree"),
        ActiveSheet::AdoptUnder(scope) => plain(format!("Which folders inside “{}” are in the tree", scope.title), "Add to Tree"),
        ActiveSheet::MailDocuments { .. } => Shape { text: Some("To: addresses or names, separated by commas (optional)"), extra: Some("Subject (the documents' names when empty)"), ..plain("Send documents by email".to_string(), "Create Email") },
        // The title and the button's words follow the ticks: the form writes them when it is drawn.
        ActiveSheet::AttachmentReview => plain(String::new(), "Done"),
        ActiveSheet::LinkMeeting => Shape { extra: Some("Note (optional; the same for all that are chosen)"), ..plain("Link meetings to this node".to_string(), "Link") },
        ActiveSheet::Updated(answer) => plain(answer.node.as_ref().map_or_else(|| "The tree was compared with its folders".to_string(), |node| format!("“{}” was compared with its folders", node.title)), "Done"),
        _ => Shape { body: Some("This sheet is not part of this build yet (plan 001, phase 7).".to_string()), ..plain("Not there yet".to_string(), "Close") },
    }
}

/// What the sheet that links meetings holds: untype's recordings once they are read, the ones chosen (by folder),
/// and how the list is shown. "Not linked anywhere" and "also move" are remembered in the preferences.
pub(crate) struct Linking {
    pub(crate) list: Option<Result<Vec<AvailableMeeting>, String>>,
    pub(crate) picked: Vec<String>,
    pub(crate) unlinked_only: bool,
    pub(crate) move_in: bool,
    pub(crate) newest: bool,
    /// The list read again after a linking that stopped part-way: taken in when the window is next drawn.
    pub(crate) fresh: Arc<Mutex<Option<Vec<AvailableMeeting>>>>,
    /// The node the recordings are linked to (its path, as `linkedIn` names it).
    pub(crate) here: String,
}

const UNLINKED_KEY: &str = "view.meetings.unlinkedOnly";
const MOVE_KEY: &str = "view.meetings.move";

/// A form's work on the window's model: it says whether it was done.
/// The sheet that chooses a node's mailbox folder.
pub(crate) struct Mailbox {
    /// None while the mailbox is being read.
    pub(crate) list: Option<Result<Vec<worktrail_view::models::MailboxFolder>, String>>,
    pub(crate) selected: Option<String>,
    pub(crate) current: Option<String>,
    /// What the tool refused the last choice for.
    pub(crate) refused: Arc<Mutex<Option<String>>>,
}

type Work = Box<dyn FnOnce(&std::sync::Arc<worktrail_view::workspace::Workspace>) -> bool + Send>;

/// Frees a form when its work ends, however it ends.
struct Freed(std::sync::Arc<std::sync::atomic::AtomicBool>);

impl Drop for Freed {
    fn drop(&mut self) {
        self.0.store(false, std::sync::atomic::Ordering::SeqCst);
    }
}

/// What the comparison with the folders found, in the sections the sheet shows: a title with its count, a note
/// under it, and its lines. A section with nothing in it is left out.
#[allow(clippy::type_complexity)]
fn updated(answer: &RefreshAnswer) -> Vec<(String, Option<&'static str>, Vec<String>)> {
    let sections: [(&str, Option<&'static str>, Vec<String>); 4] = [
        ("Back in the tree", Some("These nodes were under a folder the tree did not read."), answer.reconnected.iter().map(|one| format!("{} ({}) — {}", one.title, one.kind.label().to_lowercase(), one.path)).collect()),
        ("Now folders of the tree", Some("They hold nodes, so they became folder nodes."), answer.folders.iter().map(|one| one.path.clone()).collect()),
        ("Titles that follow a renamed folder", None, answer.retitled.iter().map(|one| format!("{} → {}", one.from, one.to)).collect()),
        ("New folders that are not nodes", Some("Their files already count as documents of the node above. Add them to the tree if they are cases."), answer.plain.iter().filter(|one| one.new).map(|one| one.path.clone()).collect()),
    ];
    sections.into_iter().filter(|(_, _, lines)| !lines.is_empty()).map(|(title, note, lines)| (format!("{title} ({})", lines.len()), note, lines)).collect()
}

impl Shell {
    /// Makes the form for the model's sheet, or lets it go, when the sheet changed.
    pub(crate) fn sync_form(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.form.as_ref().is_some_and(|form| form.done.load(std::sync::atomic::Ordering::SeqCst)) {
            self.local = None;
        }
        if let Some(form) = &self.form
            && form.folders_stale.swap(false, std::sync::atomic::Ordering::SeqCst)
            && let Some(folders) = form.folders.clone()
        {
            folders.update(cx, |folders, cx| folders.read_again(window, cx));
        }
        // A linking that stopped part-way left some recordings linked: the list is the new one, and what is linked
        // to this node now is no longer chosen.
        if let Some(linking) = self.form.as_mut().and_then(|form| form.linking.as_mut())
            && let Some(fresh) = linking.fresh.lock().unwrap().take()
        {
            let here = linking.here.clone();
            linking.picked.retain(|folder| fresh.iter().any(|meeting| &meeting.folder == folder && !meeting.linked_in.contains(&here)));
            linking.list = Some(Ok(fresh));
        }
        // The model's sheet comes first; a name the window asks for waits for it.
        let wanted = self.view.sheet.clone().map(Asked::Sheet).or_else(|| self.local.clone().map(Asked::Local));
        if self.form.as_ref().map(|form| &form.sheet) == wanted.as_ref() {
            return;
        }
        let Some(sheet) = wanted else {
            self.form = None;
            // The keys go back where they were before the sheet.
            match self.form_before.take() {
                Some(before) => window.focus(&before, cx),
                None => window.focus(&self.explorer_focus, cx),
            }
            return;
        };
        let start = match &sheet {
            Asked::Sheet(ActiveSheet::Rename(item)) => item.title.clone(),
            Asked::Sheet(ActiveSheet::Note(edit)) => edit.text.clone(),
            Asked::Sheet(ActiveSheet::MailFolder(MailFolderEdit { mode: MailFolderMode::Rename(name), .. })) => name.clone(),
            Asked::Local(local) => local.start(),
            _ => String::new(),
        };
        if self.form.is_none() {
            self.form_before = window.focused(cx);
        }
        let looks = shape(&sheet);
        let text = cx.new(|cx| InputState::new(window, cx).placeholder(looks.text.unwrap_or_default()).default_value(start.clone()));
        let lines = matches!(sheet, Asked::Sheet(ActiveSheet::Note(_))).then(|| cx.new(|cx| TextareaState::new(window, cx).auto_grow(3, 12).placeholder("Note").default_value(start)));
        let extra = cx.new(|cx| InputState::new(window, cx).placeholder(looks.extra.unwrap_or_default()));
        let find = match &sheet {
            Asked::Sheet(ActiveSheet::LinkMeeting) => "Find a recording (name, folder or date)…",
            Asked::Local(Local::MailboxFolder { .. }) => "Filter, such as “inbox alpha”",
            _ => "Find a node…",
        };
        let filter = cx.new(|cx| InputState::new(window, cx).placeholder(find));
        // Return in a one-line field is not heard here: the field passes it on and the window's `Confirm` does the
        // form's work, once. (Heard in both places, one Return made the node twice.)
        let mut heard = Vec::new();
        if let Some(lines) = &lines {
            heard.push(cx.subscribe_in(lines, window, |this: &mut Shell, _, event: &InputEvent, _, cx| {
                if matches!(event, InputEvent::PressEnter { secondary: true, .. }) {
                    this.submit_form(cx);
                }
            }));
        }
        heard.extend([cx.subscribe_in(&filter, window, |_, _, event: &InputEvent, _, cx| {
            if matches!(event, InputEvent::Change) {
                cx.notify();
            }
        })]);
        let linking = matches!(sheet, Asked::Sheet(ActiveSheet::LinkMeeting)).then(|| {
            let memory = ViewMemory::new(cx.global::<crate::keys::Keys>().store.clone());
            Linking { list: None, picked: Vec::new(), unlinked_only: memory.flag(UNLINKED_KEY), move_in: memory.flag(MOVE_KEY), newest: true, fresh: Arc::default(), here: self.view.detail.as_ref().map(|detail| detail.path.clone()).unwrap_or_default() }
        });
        if linking.is_some() {
            // untype's folders are read away from the window's thread.
            let model = self.model.clone();
            let read = cx.background_spawn(async move { model.available_meetings().map_err(|error| error.message) });
            cx.spawn_in(window, async move |this, cx| {
                let list = read.await;
                let _ = this.update(cx, |this, cx| {
                    if let Some(linking) = this.form.as_mut().and_then(|form| form.linking.as_mut()) {
                        linking.list = Some(list);
                    }
                    cx.notify();
                });
            })
            .detach();
        }
        let mailbox = match &sheet {
            Asked::Local(Local::MailboxFolder { current, .. }) => Some(Mailbox { list: None, selected: current.clone(), current: current.clone(), refused: Arc::default() }),
            _ => None,
        };
        if mailbox.is_some() {
            // The mailbox is read away from the window's thread.
            let model = self.model.clone();
            let read = cx.background_spawn(async move { model.mailbox_folders().map_err(|error| error.message) });
            cx.spawn_in(window, async move |this, cx| {
                let list = read.await;
                let _ = this.update(cx, |this, cx| {
                    if let Some(mailbox) = this.form.as_mut().and_then(|form| form.mailbox.as_mut()) {
                        mailbox.list = Some(list);
                    }
                    cx.notify();
                });
            })
            .detach();
        }
        let first = if looks.text.is_some() { &text } else if looks.nodes || linking.is_some() || mailbox.is_some() { &filter } else { &extra };
        // What is there is selected: typing replaces a name, as in every rename.
        match &lines {
            Some(lines) => lines.update(cx, |input, cx| input.focus(window, cx)),
            None => first.update(cx, |input, cx| {
                input.focus(window, cx);
                input.select_all(window, cx);
            }),
        }
        let kind = match &sheet {
            Asked::Sheet(ActiveSheet::NewNode { parent: None }) => NodeKind::Folder,
            _ => NodeKind::Project,
        };
        let prompts = match &sheet {
            Asked::Sheet(ActiveSheet::ProjectSettings(item)) => {
                let (desk, item) = (self.desk.clone(), item.clone());
                let editor = cx.new(|cx| crate::prompts::PromptsEditor::new(desk, Some(item), window, cx));
                // The sheet draws no field of its own: the editor takes the keys, so that Return and Escape reach the window.
                let keys = editor.read(cx).keys();
                window.focus(&keys, cx);
                Some(editor)
            }
            _ => None,
        };
        let folders = match &sheet {
            Asked::Sheet(ActiveSheet::Adopt) => Some(None),
            Asked::Sheet(ActiveSheet::AdoptUnder(scope)) => Some(Some(scope.clone())),
            _ => None,
        }
        .map(|scope| {
            let model = self.model.clone();
            let folders = cx.new(|cx| crate::adopt::FoldersSheet::new(model, scope, window, cx));
            // As with the prompts: the sheet draws no field of its own, and the keys must rest in something drawn.
            let keys = folders.read(cx).keys();
            window.focus(&keys, cx);
            folders
        });
        // Only a sheet without a field holds the keys itself: in the others a click beside a field leaves them there.
        let keys = (lines.is_none() && looks.text.is_none() && !looks.nodes && looks.extra.is_none() && folders.is_none() && prompts.is_none() && linking.is_none() && mailbox.is_none()).then(|| cx.focus_handle());
        if let Some(keys) = &keys {
            window.focus(keys, cx);
        }
        let mailing = match &sheet {
            Asked::Sheet(ActiveSheet::MailDocuments { chosen }) => Some(chosen.clone()),
            _ => None,
        };
        // What the tool stands behind is ticked to begin with: copies, and earlier versions in the same conversation.
        let review = matches!(sheet, Asked::Sheet(ActiveSheet::AttachmentReview)).then(|| (self.view.attachment_proposals.iter().filter(|one| one.strong).map(|one| one.file.clone()).collect(), false));
        let keys = if review.is_some() { Some(cx.focus_handle()) } else { keys };
        if let (Some(_), Some(keys)) = (&review, &keys) {
            window.focus(keys, cx);
        }
        let picked = match &sheet {
            Asked::Local(Local::Gather(plan)) => plan.to_move.iter().map(|row| row.key.clone()).collect(),
            Asked::Local(Local::Disclaimers(plan)) => plan.keys(),
            _ => Vec::new(),
        };
        let by_email = matches!(&sheet, Asked::Local(Local::Disclaimers(plan)) if plan.starts_by_email());
        self.form = Some(Form { opened: Vec::new(), by_email, picked, sheet, mailbox, review, mailing, keys, folders, folders_stale: Arc::default(), linking, prompts, text, lines, extra, filter, kind, target: None, busy: Default::default(), done: Default::default(), _heard: heard });
    }

    /// What the form's first field holds now (the note's text, for a note): for the tests, since the field of
    /// several lines takes no id of its own.
    pub fn form_text(&self, cx: &App) -> Option<String> {
        let form = self.form.as_ref()?;
        Some(match &form.lines {
            Some(lines) => lines.read(cx).value().to_string(),
            None => form.text.read(cx).value().to_string(),
        })
    }

    pub(crate) fn cancel_form(&mut self) {
        if self.form.as_ref().is_some_and(|form| matches!(form.sheet, Asked::Local(_))) {
            self.local = None;
            self.dirty.store(true, std::sync::atomic::Ordering::SeqCst);
        } else {
            self.run(|model| model.set_sheet(None));
        }
    }

    /// Does what the form is for. A form that lacks what it needs stays as it is; one whose work is being done
    /// does not hear a second Return.
    /// Whether the sheet's yes can be used now, by its button or Return (`canAct` of the Swift app's sheets).
    pub(crate) fn can_act(&self, cx: &App) -> bool {
        let Some(form) = &self.form else { return false };
        let text = form.lines.as_ref().map_or_else(|| form.text.read(cx).value().to_string(), |lines| lines.read(cx).value().to_string());
        let clean = text.trim();
        match &form.sheet {
            Asked::Sheet(ActiveSheet::NewNode { .. }) => !clean.is_empty(),
            Asked::Sheet(ActiveSheet::Rename(item)) => !clean.is_empty() && clean != item.title,
            Asked::Sheet(ActiveSheet::Move(_) | ActiveSheet::AddReference) => form.target.is_some(),
            Asked::Sheet(ActiveSheet::Note(edit)) => clean != edit.text.trim(),
            Asked::Sheet(ActiveSheet::MailFolder(edit)) => match &edit.mode {
                MailFolderMode::New => !clean.is_empty() && !clean.contains('/'),
                MailFolderMode::Rename(old) => !clean.is_empty() && !clean.contains('/') && clean != old,
                MailFolderMode::Remove(_) => true,
            },
            _ => true,
        }
    }

    pub(crate) fn submit_form(&mut self, cx: &mut Context<Self>) {
        use std::sync::atomic::Ordering;
        if !self.can_act(cx) {
            return;
        }
        let Some(form) = &self.form else { return };
        if form.busy.load(Ordering::SeqCst) {
            return;
        }
        let text = match &form.lines {
            Some(lines) => lines.read(cx).value().to_string(),
            None => form.text.read(cx).value().to_string(),
        };
        let name = text.trim().to_string();
        let extra = form.extra.read(cx).value().trim().to_string();
        let kind = form.kind;
        let form_filter = form.filter.read(cx).value().to_string();
        let target = form.target.clone();
        let nodes = all_nodes(&self.view.roots);
        let chosen = target.as_ref().and_then(|id| nodes.iter().find(|node| &node.id == id).cloned());
        // The work, when the form has what it needs: it says whether it was done, and then the sheet closes.
        let asked = form.sheet.clone();
        let local = matches!(asked, Asked::Local(_));
        let inside = |inside: String, name: &str| if inside.is_empty() { name.to_string() } else { format!("{inside}/{name}") };
        let sheet = match asked {
            Asked::Sheet(sheet) => sheet,
            Asked::Local(Local::MailboxFolder { node, current }) => {
                let Some(mailbox) = self.form.as_mut().and_then(|form| form.mailbox.as_mut()) else { return };
                let filter = form_filter;
                let shown = worktrail_view::models::MailboxFolder::matching(mailbox.list.as_ref().and_then(|list| list.as_ref().ok()).map_or(&[][..], Vec::as_slice), &filter);
                // Return in the filter picks the only match; the next one chooses it.
                let picked = match &mailbox.selected {
                    Some(selected) if Some(selected) != current.as_ref() => selected.clone(),
                    _ if shown.len() == 1 && Some(&shown[0].path) != current.as_ref() => {
                        mailbox.selected = Some(shown[0].path.clone());
                        cx.notify();
                        return;
                    }
                    _ => return,
                };
                self.set_mailbox_folder(node, Some(picked));
                return;
            }
            Asked::Local(Local::Notice { .. }) => {
                self.cancel_form();
                return;
            }
            Asked::Local(Local::Disclaimers(plan)) => {
                let cuts = plan.cuts(&form.picked);
                if cuts.is_empty() {
                    return;
                }
                self.work_of_form(Box::new(move |model| model.remove_disclaimers(&cuts)), true);
                return;
            }
            Asked::Local(Local::Gather(plan)) => {
                // In the order of the plan; only what is ticked moves.
                let only: Vec<String> = plan.to_move.iter().map(|row| row.key.clone()).filter(|key| form.picked.contains(key)).collect();
                if only.is_empty() {
                    return;
                }
                self.work_of_form(
                    Box::new(move |model| {
                        model.gather_mail(&only);
                        true
                    }),
                    true,
                );
                return;
            }
            Asked::Local(Local::Collect(plan)) => {
                if plan.to_save.is_empty() || self.view.gathering.is_some() {
                    return;
                }
                self.work_of_form(Box::new(move |model| model.collect_mail(true).is_some()), true);
                return;
            }
            Asked::Local(_) if name.is_empty() => return,
            Asked::Local(what) => {
                let work: Work = match what {
                    // Handled above: it has no name to take.
                    Local::MailboxFolder { .. } | Local::Gather(_) | Local::Collect(_) | Local::Notice { .. } | Local::Disclaimers(_) => return,
                    Local::RenameFile(file) => Box::new(move |model| model.rename_file(&file, &name)),
                    Local::NewFolder { inside: folder } => {
                        let path = inside(folder, &name);
                        Box::new(move |model| model.make_folder(&path))
                    }
                    Local::RenameDocument(document) => {
                        // Renamed, it stays chosen under its new name (the extension stays, as the tool keeps it).
                        let soon = self.choose_soon.clone();
                        Box::new(move |model| {
                            let done = model.rename_document(&document, &name);
                            if done {
                                let ending = document.name.rsplit_once('.').map(|(_, ending)| format!(".{ending}")).unwrap_or_default();
                                let new_name = if name.to_lowercase().ends_with(&ending.to_lowercase()) { name.clone() } else { format!("{name}{ending}") };
                                let folder = document.file.rsplit_once('/').map_or("", |(folder, _)| folder);
                                *soon.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(format!("{folder}/{new_name}"));
                            }
                            done
                        })
                    }
                    Local::NewDocumentFolder { node, inside: folder } => {
                        let path = inside(folder, &name);
                        Box::new(move |model| model.add_document_folder(&node, &path))
                    }
                    Local::RenameDocumentFolder(folder) => Box::new(move |model| model.rename_document_folder(&folder, &name)),
                    Local::NewDocument { node, kind } => {
                        // A name typed with its extension does not get it twice.
                        let ending = format!(".{kind}");
                        let name = if name.to_lowercase().ends_with(&ending) { name } else { format!("{name}{ending}") };
                        // Made, it is chosen among the documents and opened in its program (the Swift app's way).
                        let (left, soon) = (self.left.clone(), self.choose_soon.clone());
                        Box::new(move |model| match model.new_document(&node, &name) {
                            Some(file) => {
                                *soon.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(file.clone());
                                let open = model.open_file(Some(&file));
                                left.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).push((None, open));
                                true
                            }
                            None => false,
                        })
                    }
                };
                self.work_of_form(work, local);
                return;
            }
        };
        let work: Work = match sheet {
            ActiveSheet::NewNode { parent } if !name.is_empty() => Box::new(move |model| model.add_node(parent.as_ref(), &name, kind, &extra)),
            ActiveSheet::Rename(item) if !name.is_empty() => Box::new(move |model| model.rename(&item, &name)),
            ActiveSheet::Move(item) if target.is_some() => Box::new(move |model| model.move_node(&item, chosen.as_ref())),
            ActiveSheet::AddReference => match chosen {
                Some(chosen) => Box::new(move |model| model.add_reference(&chosen, &extra)),
                None => return,
            },
            // A note is kept as it was written, its lines too.
            ActiveSheet::Note(edit) => Box::new(move |model| model.annotate(&edit, text.trim_end())),
            ActiveSheet::MailFolder(edit) => {
                let taken = self.view.mail_folders.iter().any(|folder| folder.name.to_lowercase() == name.to_lowercase());
                match edit.mode {
                    MailFolderMode::Remove(folder) => Box::new(move |model| model.remove_mail_folder(&folder.name)),
                    _ if name.is_empty() => return,
                    // Said here, before the tool is asked: the form stays for another name.
                    _ if name.contains('/') => return self.model.say("A folder's name cannot have “/” in it."),
                    MailFolderMode::Rename(old) if old == name => Box::new(|_| true),
                    _ if taken => return self.model.say(&format!("There is a folder “{name}” already.")),
                    MailFolderMode::New => Box::new(move |model| model.add_mail_folder(&name, &edit.emails, &edit.files)),
                    MailFolderMode::Rename(old) => {
                        // What is kept of the folder being open follows its name.
                        if self.lists.folders_open.remove(&old) {
                            self.lists.folders_open.insert(name.clone());
                            self.remember_set(crate::lists::FOLDERS_OPEN, &self.lists.folders_open, cx);
                        }
                        Box::new(move |model| model.rename_mail_folder(&old, &name))
                    }
                }
            }
            ActiveSheet::NewNode { .. } | ActiveSheet::Rename(_) | ActiveSheet::Move(_) => return,
            ActiveSheet::Adopt | ActiveSheet::AdoptUnder(_) => {
                let Some(folders) = &form.folders else { return };
                let scan = folders.read(cx).scan();
                if !scan.can_act() {
                    return;
                }
                let (add, release) = scan.decided();
                let stale = form.folders_stale.clone();
                Box::new(move |model| {
                    let done = model.apply_folders(&add, &release);
                    stale.store(!done, Ordering::SeqCst);
                    done
                })
            }
            ActiveSheet::AttachmentReview => {
                let Some((picked, settle)) = &form.review else { return };
                if picked.is_empty() && !settle {
                    return;
                }
                let (archive, others): (Vec<_>, Vec<_>) = self.view.attachment_proposals.iter().cloned().partition(|one| picked.contains(&one.file));
                let keep = if *settle { others } else { Vec::new() };
                Box::new(move |model| model.settle_review(&archive, &keep))
            }
            ActiveSheet::MailDocuments { .. } => {
                let Some(picked) = &form.mailing else { return };
                // In the order of the list; a document that left the list since is not sent.
                // With the nodes inside shown, their documents go too: the tool takes a document of the node or of a node under it.
                let files: Vec<String> = self.view.documents.iter().map(|document| document.file.clone()).filter(|file| picked.contains(file)).collect();
                if files.is_empty() {
                    return;
                }
                let to: Vec<String> = text.split([',', ';', '\n']).map(|one| one.trim().to_string()).filter(|one| !one.is_empty()).collect();
                Box::new(move |model| model.mail_documents(&files, &to, &extra))
            }
            ActiveSheet::LinkMeeting => {
                let Some(linking) = &form.linking else { return };
                // In the order of the list, whatever the order they were chosen in.
                let chosen: Vec<AvailableMeeting> = linking.list.as_ref().and_then(|list| list.as_ref().ok()).into_iter().flatten().filter(|meeting| linking.picked.contains(&meeting.folder)).cloned().collect();
                if chosen.is_empty() {
                    return;
                }
                let (move_in, fresh) = (linking.move_in, linking.fresh.clone());
                Box::new(move |model| {
                    let done = model.link_meetings(&chosen, &extra, move_in);
                    if !done && let Ok(list) = model.available_meetings() {
                        *fresh.lock().unwrap() = Some(list);
                    }
                    done
                })
            }
            _ => {
                self.cancel_form();
                return;
            }
        };
        self.work_of_form(work, local);
    }

    /// Sets a node's mailbox folder from its sheet (none: clears it); what the tool refuses stays in the sheet.
    pub(crate) fn set_mailbox_folder(&mut self, node: String, folder: Option<String>) {
        if self.form.as_ref().is_none_or(|form| form.busy.load(std::sync::atomic::Ordering::SeqCst)) {
            return;
        }
        let Some(refused) = self.form.as_ref().and_then(|form| form.mailbox.as_ref()).map(|mailbox| mailbox.refused.clone()) else { return };
        let work: Work = Box::new(move |model| {
            let problem = model.set_mailbox_folder(folder.as_deref(), &node);
            let done = problem.is_none();
            *refused.lock().unwrap() = problem;
            done
        });
        self.work_of_form(work, true);
    }

    /// Gives the form's work to the worker. Done, the model's sheet closes, or the window's own form is marked done.
    fn work_of_form(&mut self, work: Work, local: bool) {
        use std::sync::atomic::Ordering;
        let Some(form) = &self.form else { return };
        let (busy, done) = (form.busy.clone(), form.done.clone());
        busy.store(true, Ordering::SeqCst);
        let dirty = self.dirty.clone();
        self.run(move |model| {
            let _free = Freed(busy);
            // What an earlier try was refused for is no longer true of this one.
            model.dismiss_error();
            if work(model) {
                if local {
                    done.store(true, Ordering::SeqCst);
                    dirty.store(true, Ordering::SeqCst);
                } else {
                    model.set_sheet(None);
                }
            }
        });
    }

    pub(crate) fn form(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let form = self.form.as_ref()?;
        let theme = cx.theme().clone();
        let looks = shape(&form.sheet);
        let mut fields = v_flex().gap_2();
        match &form.lines {
            Some(lines) => fields = fields.child(Textarea::new(lines)),
            None if looks.text.is_some() => fields = fields.child(Input::new(&form.text).id("form-text")),
            None => {}
        }
        if looks.kinds {
            fields = fields.child(h_flex().gap_1().children(NodeKind::ALL.into_iter().map(|kind| {
                let button = Button::new(SharedString::from(format!("form-kind-{}", kind.id()))).small().label(kind.label());
                if kind == form.kind { button.primary() } else { button }.on_click(cx.listener(move |this, _, _, cx| {
                    if let Some(form) = &mut this.form {
                        form.kind = kind;
                    }
                    cx.notify();
                }))
            })));
        }
        if looks.nodes {
            // A node cannot go under itself or under what is inside it; a reference is to another node.
            let (apart, inside): (Option<String>, Vec<String>) = match &form.sheet {
                Asked::Sheet(ActiveSheet::Move(item)) => (Some(item.id.clone()), item.flattened().into_iter().map(|node| node.id).collect()),
                _ => (self.view.selection.clone(), Vec::new()),
            };
            let wanted = form.filter.read(cx).value().to_lowercase();
            let mut rows: Vec<(String, String, String)> = Vec::new();
            // To the top level: a switch above the list, which then cannot be chosen from (the Swift app's toggle).
            let to_top = looks.top_level && form.target.as_deref() == Some("");
            if looks.top_level {
                fields = fields.child(h_flex().child(Button::new("form-to-top").ghost().small().label(format!("{} To the top level, as a project collection", if to_top { "☑" } else { "☐" })).on_click(cx.listener(move |this, _, _, cx| {
                    if let Some(form) = &mut this.form {
                        form.target = if to_top { None } else { Some(String::new()) };
                    }
                    cx.notify();
                }))));
            }
            rows.extend(all_nodes(&self.view.roots).into_iter().filter(|node| apart.as_deref() != Some(node.id.as_str()) && !inside.contains(&node.id)).filter(|node| wanted.is_empty() || node.title.to_lowercase().contains(&wanted) || node.path.to_lowercase().contains(&wanted)).map(|node| (node.id, node.title, node.path)));
            fields = fields.child(Input::new(&form.filter).id("form-filter")).child(div().id("form-nodes").h(px(220.)).overflow_y_scroll().border_1().border_color(theme.border).rounded_md().children(rows.into_iter().map(|(id, title, path)| {
                let chosen = form.target.as_deref() == Some(id.as_str());
                let pick = id.clone();
                h_flex()
                    .id(SharedString::from(format!("form-node-{id}")))
                    .test_support()
                    .aria_label(title.clone())
                    .px_2()
                    .h(px(26.))
                    .gap_2()
                    .when(chosen, |row| row.bg(theme.accent))
                    .child(div().flex_none().child(title))
                    .child(div().flex_1().min_w_0().truncate().text_xs().text_color(theme.muted_foreground).child(path))
                    .when(to_top, |row| row.opacity(0.4))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if let Some(form) = &mut this.form
                            && !to_top
                        {
                            form.target = Some(pick.clone());
                        }
                        cx.notify();
                    }))
            })));
        }
        let mut yes = looks.yes.to_string();
        // A note emptied is taken away: the button says so.
        if let Asked::Sheet(ActiveSheet::Note(edit)) = &form.sheet
            && !edit.text.trim().is_empty()
            && form.lines.as_ref().map_or_else(|| form.text.read(cx).value().to_string(), |lines| lines.read(cx).value().to_string()).trim().is_empty()
        {
            yes = "Remove Note".to_string();
        }
        let able = self.can_act(cx);
        if let Some(linking) = &form.linking {
            let tick = |on: bool, label: &str| format!("{} {label}", if on { "☑" } else { "☐" });
            let flag = |id: &'static str, label: String, key: Option<&'static str>, pick: fn(&mut Linking) -> &mut bool, cx: &mut Context<Self>| {
                Button::new(id).ghost().small().label(label).on_click(cx.listener(move |this, _, _, cx| {
                    if let Some(linking) = this.form.as_mut().and_then(|form| form.linking.as_mut()) {
                        let value = pick(linking);
                        *value = !*value;
                        if let Some(key) = key {
                            let _ = ViewMemory::new(cx.global::<crate::keys::Keys>().store.clone()).save_flag(*value, key);
                        }
                    }
                    cx.notify();
                }))
            };
            fields = fields.child(Input::new(&form.filter).id("form-filter").small()).child(
                h_flex()
                    .gap_2()
                    .child(flag("link-unlinked", tick(linking.unlinked_only, "Not linked anywhere"), Some(UNLINKED_KEY), |linking| &mut linking.unlinked_only, cx))
                    .child(flag("link-order", if linking.newest { "Newest First".to_string() } else { "Oldest First".to_string() }, None, |linking| &mut linking.newest, cx)),
            );
            match &linking.list {
                None => fields = fields.child(div().id("link-reading").text_sm().text_color(theme.muted_foreground).child("Reading untype's meetings…")),
                Some(Err(problem)) => fields = fields.child(div().id("link-problem").test_support().aria_label(problem.clone()).text_sm().text_color(theme.danger).child(format!("Cannot read the meetings. {problem}"))),
                Some(Ok(list)) => {
                    let wanted = form.filter.read(cx).value().to_lowercase();
                    let mut shown: Vec<&AvailableMeeting> = list
                        .iter()
                        .filter(|meeting| !linking.unlinked_only || meeting.linked_in.is_empty())
                        .filter(|meeting| wanted.is_empty() || [meeting.name(), meeting.folder.clone(), meeting.date.clone()].iter().any(|field| field.to_lowercase().contains(&wanted)))
                        .collect();
                    shown.sort_by(|a, b| if linking.newest { b.date.cmp(&a.date) } else { a.date.cmp(&b.date) });
                    let mut rows = v_flex().id("link-list").h(px(260.)).overflow_y_scroll().border_1().border_color(theme.border).rounded_md();
                    if shown.is_empty() {
                        rows = rows.child(div().id("link-none").test_support().aria_label("no recordings").p_2().text_sm().text_color(theme.muted_foreground).child(if list.is_empty() { "untype's folder has no recordings." } else { "No recording matches." }));
                    }
                    let unseen = linking.picked.iter().filter(|folder| !shown.iter().any(|meeting| &&meeting.folder == folder)).count();
                    for meeting in shown {
                        let linked_here = meeting.linked_in.contains(&linking.here);
                        let picked = linking.picked.contains(&meeting.folder);
                        let folder = meeting.folder.clone();
                        let mut facts = vec![meeting.date.clone()];
                        if meeting.has_minutes {
                            facts.push("minutes".to_string());
                        }
                        if let Some(holder) = &meeting.held_by {
                            facts.push(format!("kept in {holder}"));
                        }
                        facts.extend(meeting.folder_line());
                        if linked_here {
                            facts.push("linked to this node".to_string());
                        }
                        let elsewhere: Vec<&str> = meeting.linked_in.iter().filter(|node| *node != &linking.here).map(String::as_str).collect();
                        if !elsewhere.is_empty() {
                            facts.push(format!("linked in {}", elsewhere.join(", ")));
                        }
                        rows = rows.child(
                            h_flex()
                                .id(SharedString::from(format!("link-{}", meeting.folder)))
                                .test_support()
                                .aria_label(format!("{} · {}{}", meeting.name(), facts.join(" · "), if picked { " · chosen" } else { "" }))
                                .gap_2()
                                .px_2()
                                .py_1()
                                .when(!linked_here, |row| row.cursor_pointer())
                                .when(linked_here, |row| row.text_color(theme.muted_foreground))
                                .when(picked, |row| row.bg(theme.accent))
                                .child(div().child(if linked_here { "·" } else if picked { "☑" } else { "☐" }))
                                .child(v_flex().flex_1().min_w_0().child(div().truncate().child(meeting.name())).child(div().text_xs().text_color(theme.muted_foreground).truncate().child(facts.join(" · "))))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    if let Some(linking) = this.form.as_mut().and_then(|form| form.linking.as_mut()).filter(|_| !linked_here) {
                                        match linking.picked.iter().position(|one| one == &folder) {
                                            Some(at) => {
                                                linking.picked.remove(at);
                                            }
                                            None => linking.picked.push(folder.clone()),
                                        }
                                    }
                                    cx.notify();
                                })),
                        );
                    }
                    fields = fields.child(rows);
                    if unseen > 0 {
                        // What is chosen is linked also when the search or the tick leaves it out of the list.
                        let said = format!("{unseen} chosen {} not in the list as it is shown.", if unseen == 1 { "is" } else { "are" });
                        fields = fields.child(div().id("link-unseen").test_support().aria_label(said.clone()).text_xs().text_color(theme.warning).child(said));
                    }
                }
            }
            let count = linking.picked.len();
            yes = match (linking.move_in, count) {
                (true, _) => "Link and Move".to_string(),
                (false, n) if n > 1 => format!("Link {n}"),
                _ => "Link".to_string(),
            };
        }
        if looks.extra.is_some() {
            fields = fields.child(Input::new(&form.extra).id("form-extra"));
        }
        if let Some(linking) = &form.linking {
            let label = format!("{} Also move the recording(s) into this node's folder", if linking.move_in { "☑" } else { "☐" });
            fields = fields
                .child(h_flex().child(Button::new("link-move").ghost().small().label(label).on_click(cx.listener(|this, _, _, cx| {
                    if let Some(linking) = this.form.as_mut().and_then(|form| form.linking.as_mut()) {
                        linking.move_in = !linking.move_in;
                        let _ = ViewMemory::new(cx.global::<crate::keys::Keys>().store.clone()).save_flag(linking.move_in, MOVE_KEY);
                    }
                    cx.notify();
                }))))
                .child(div().text_xs().text_color(theme.muted_foreground).child("A recording moved into the node travels with its folder; one that a node already holds stays where it is."));
        }
        if let Some(body) = &looks.body {
            fields = fields.child(div().id("form-body").test_support().aria_label(body.clone()).text_sm().text_color(theme.muted_foreground).child(body.clone()));
        }
        if let (Some(mailbox), Asked::Local(Local::MailboxFolder { node, .. })) = (&form.mailbox, &form.sheet) {
            fields = fields
                .child(div().text_sm().text_color(theme.muted_foreground).child("The folder of your mailbox that gathers this node's emails. Type words of its path to narrow the list."))
                .child(Input::new(&form.filter).id("form-filter"));
            let wanted = form.filter.read(cx).value().to_string();
            let mut counted = None;
            match &mailbox.list {
                None => fields = fields.child(div().id("mailbox-reading").test_support().aria_label("reading").h(px(260.)).text_sm().text_color(theme.muted_foreground).child("Reading the mailbox's folders…")),
                Some(Err(problem)) => fields = fields.child(div().id("mailbox-problem").test_support().aria_label(problem.clone()).h(px(260.)).text_sm().text_color(theme.danger).child(problem.clone())),
                Some(Ok(all)) => {
                    let shown = worktrail_view::models::MailboxFolder::matching(all, &wanted);
                    counted = Some((shown.len(), all.len()));
                    if shown.is_empty() {
                        fields = fields.child(div().id("mailbox-none").test_support().aria_label("none").h(px(260.)).text_sm().text_color(theme.muted_foreground).child(format!("No folder matches “{wanted}”.")));
                    } else {
                        let mut list = v_flex().id("mailbox-list").h(px(260.)).overflow_y_scroll().border_1().border_color(theme.border).rounded_md();
                        for (ix, folder) in shown.iter().enumerate() {
                            let on = mailbox.selected.as_deref() == Some(folder.path.as_str());
                            let path = folder.path.clone();
                            let counts = match (folder.total, folder.unread) {
                                (Some(total), Some(unread)) if unread > 0 => format!("{total} · {unread} unread"),
                                (Some(total), _) => total.to_string(),
                                _ => String::new(),
                            };
                            list = list.child(
                                h_flex()
                                    .id(SharedString::from(format!("mailbox-row-{ix}")))
                                    .test_support()
                                    .aria_label(format!("{}{}", folder.path, if on { " · chosen" } else { "" }))
                                    .gap_2()
                                    .px_2()
                                    .py_1()
                                    .cursor_pointer()
                                    .when(on, |row| row.bg(theme.accent))
                                    // Narrowed, a folder is shown by its whole path; all of them, as a tree.
                                    .child(div().flex_1().min_w_0().truncate().child(if wanted.trim().is_empty() { format!("{}{}", "   ".repeat(folder.depth.max(0) as usize), folder.name) } else { folder.path.clone() }))
                                    .child(div().text_xs().text_color(theme.muted_foreground).child(counts))
                                    .on_click(cx.listener(move |this, event: &ClickEvent, _, cx| {
                                        if let Some(mailbox) = this.form.as_mut().and_then(|form| form.mailbox.as_mut()) {
                                            mailbox.selected = Some(path.clone());
                                        }
                                        // A double click chooses it, as Return does.
                                        if event.click_count() == 2 {
                                            this.submit_form(cx);
                                        }
                                        cx.notify();
                                    })),
                            );
                        }
                        fields = fields.child(list);
                    }
                }
            }
            if let Some(problem) = mailbox.refused.lock().unwrap().clone() {
                fields = fields.child(div().id("mailbox-refused").test_support().aria_label(problem.clone()).text_sm().text_color(theme.danger).child(problem));
            }
            fields = fields.child(match (&mailbox.current, counted) {
                (Some(current), _) => {
                    let node = node.clone();
                    h_flex()
                        .justify_between()
                        .child(div().id("mailbox-now").test_support().aria_label(format!("Now: {current}")).text_xs().text_color(theme.muted_foreground).truncate().child(format!("Now: {current}")))
                        .child(Button::new("mailbox-clear").ghost().small().label("Clear").on_click(cx.listener(move |this, _, _, _| this.set_mailbox_folder(node.clone(), None))))
                }
                (None, Some((shown, all))) => h_flex().child(div().id("mailbox-count").test_support().aria_label(format!("{shown} of {all} folders")).text_xs().text_color(theme.muted_foreground).child(format!("{shown} of {all} folders"))),
                (None, None) => h_flex(),
            });
        }
        let mut title = looks.title.clone();
        match &form.sheet {
            Asked::Local(Local::Gather(plan)) => {
                let (named, does, body) = self.gather_fields(plan, &form.picked, cx);
                (title, yes) = (named, does);
                fields = fields.child(body);
            }
            Asked::Local(Local::Disclaimers(plan)) => {
                let (named, does, body) = self.clean_fields(plan, &form.picked, &form.opened, form.by_email, cx);
                (title, yes) = (named, does);
                fields = fields.child(body);
            }
            Asked::Local(Local::Collect(plan)) => {
                let (named, does, body) = self.collect_fields(plan, cx);
                (title, yes) = (named, does);
                fields = fields.child(body);
            }
            _ => {}
        }
        if let Some((picked, settle)) = &form.review {
            let proposals = &self.view.attachment_proposals;
            // Only what is still proposed counts: the list may have been read again since a tick.
            let ticked = proposals.iter().filter(|one| picked.contains(&one.file)).count();
            title = format!("Move {ticked} older attachment(s) to History?");
            yes = if ticked == 0 { "Done" } else { "Move to History" }.to_string();
            let all: Vec<String> = proposals.iter().map(|one| one.file.clone()).collect();
            let ticks = |id: &'static str, label: &'static str, to: Vec<String>, cx: &mut Context<Self>| {
                Button::new(id).ghost().small().label(label).on_click(cx.listener(move |this, _, _, cx| {
                    if let Some((picked, _)) = this.form.as_mut().and_then(|form| form.review.as_mut()) {
                        *picked = to.clone();
                    }
                    cx.notify();
                }))
            };
            // The proposals under the attachment that is current, in the order the tool gives them.
            let mut order: Vec<&str> = Vec::new();
            for proposal in proposals {
                if !order.contains(&proposal.replaced_by.file.as_str()) {
                    order.push(&proposal.replaced_by.file);
                }
            }
            let opens = |file: String| cx.listener(move |this: &mut Self, _: &ClickEvent, _, cx| {
                let what = this.model.open_file(Some(&file));
                this.open(what, cx);
            });
            let mut list = v_flex().id("review-list").max_h(px(420.)).overflow_y_scroll().border_1().border_color(theme.border).rounded_md();
            for (group, current) in order.into_iter().enumerate() {
                let old: Vec<_> = proposals.iter().filter(|one| one.replaced_by.file == current).collect();
                let Some(first) = old.first() else { continue };
                let now = &first.replaced_by;
                list = list.child(
                    h_flex()
                        .id(SharedString::from(format!("review-current-{group}")))
                        .test_support()
                        .aria_label(format!("Current: {}", now.name))
                        .gap_2()
                        .px_2()
                        .py_1()
                        .bg(theme.muted)
                        .text_sm()
                        .child(div().text_color(theme.muted_foreground).child("Current:"))
                        .child(div().flex_1().min_w_0().child(div().id(SharedString::from(format!("review-current-open-{group}"))).truncate().cursor_pointer().child(now.name.clone()).on_click(opens(now.file.clone()))))
                        .child(div().text_xs().text_color(theme.muted_foreground).child(crate::shell::when(now.sent.as_deref()))),
                );
                for proposal in old {
                    let on = picked.contains(&proposal.file);
                    let file = proposal.file.clone();
                    let at = proposals.iter().position(|one| one.file == proposal.file).unwrap_or(0);
                    let why = format!("{}{}", proposal.why(), if proposal.document { " · marked as a document" } else { "" });
                    list = list.child(
                        h_flex()
                            .id(SharedString::from(format!("review-row-{at}")))
                            .test_support()
                            .aria_label(format!("{} · {} · {}", proposal.name, why, if on { "ticked" } else { "not ticked" }))
                            .gap_2()
                            .px_2()
                            .py_1()
                            .child(div().id(SharedString::from(format!("review-tick-{at}"))).test_support().aria_label("tick").cursor_pointer().child(if on { "☑" } else { "☐" }).on_click(cx.listener(move |this, _, _, cx| {
                                if let Some((picked, _)) = this.form.as_mut().and_then(|form| form.review.as_mut()) {
                                    match picked.iter().position(|one| one == &file) {
                                        Some(at) => {
                                            picked.remove(at);
                                        }
                                        None => picked.push(file.clone()),
                                    }
                                }
                                cx.notify();
                            })))
                            .child(
                                v_flex()
                                    .flex_1()
                                    .min_w_0()
                                    .child(div().id(SharedString::from(format!("review-open-{at}"))).truncate().cursor_pointer().child(proposal.name.clone()).on_click(opens(proposal.file.clone())))
                                    .child(div().text_xs().text_color(theme.muted_foreground).truncate().child(why)),
                            )
                            .child(div().text_xs().text_color(theme.muted_foreground).child(worktrail_view::format::size(proposal.size, worktrail_view::format::FormatLocale::EnGb)))
                            .child(div().text_xs().text_color(theme.muted_foreground).child(crate::shell::when(proposal.sent.as_deref()))),
                    );
                }
            }
            let settle = *settle;
            fields = fields
                .child(div().text_sm().text_color(theme.muted_foreground).child("Proposed from the files' content, names and dates; the documents themselves are not read. Ticked: copies, and earlier versions in the same conversation. History only shows them apart: every file stays where it is."))
                .child(h_flex().gap_1().child(ticks("review-all", "Tick All", all, cx)).child(ticks("review-none", "Tick None", Vec::new(), cx)))
                .child(list)
                .child(h_flex().child(Button::new("review-settle").ghost().small().label(format!("{} Do not propose the ones I leave unticked again", if settle { "☑" } else { "☐" })).on_click(cx.listener(|this, _, _, cx| {
                    if let Some((_, settle)) = this.form.as_mut().and_then(|form| form.review.as_mut()) {
                        *settle = !*settle;
                    }
                    cx.notify();
                }))));
        }
        if let Some(picked) = &form.mailing {
            let mut list = v_flex().id("mail-list").max_h(px(260.)).overflow_y_scroll().border_1().border_color(theme.border).rounded_md();
            for (ix, document) in self.view.documents.iter().enumerate() {
                let on = picked.contains(&document.file);
                let file = document.file.clone();
                list = list.child(
                    h_flex()
                        .id(SharedString::from(format!("mail-doc-{ix}")))
                        .test_support()
                        .aria_label(format!("{} · {}", document.name, if on { "ticked" } else { "not ticked" }))
                        .gap_2()
                        .px_2()
                        .py_1()
                        .cursor_pointer()
                        .child(if on { "☑" } else { "☐" })
                        .child(div().flex_1().min_w_0().truncate().child(document.name.clone()))
                        .child(div().text_xs().text_color(theme.muted_foreground).child(worktrail_view::format::size(document.size, worktrail_view::format::FormatLocale::EnGb)))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if let Some(picked) = this.form.as_mut().and_then(|form| form.mailing.as_mut()) {
                                match picked.iter().position(|one| one == &file) {
                                    Some(at) => {
                                        picked.remove(at);
                                    }
                                    None => picked.push(file.clone()),
                                }
                            }
                            cx.notify();
                        })),
                );
            }
            fields = fields.child(div().text_sm().text_color(theme.muted_foreground).child("A new email opens in M365Mail with these attached, to finish and send there. Nothing is sent from here.")).child(list);
        }
        if let Asked::Sheet(ActiveSheet::Updated(answer)) = &form.sheet {
            let sections = updated(answer);
            let mut found = v_flex().id("updated").max_h(px(360.)).overflow_y_scroll().gap_3();
            if answer.is_unchanged() {
                found = found.child(div().id("updated-nothing").test_support().aria_label("nothing changed").text_sm().text_color(theme.muted_foreground).child("Nothing changed: the tree matches the folders."));
            }
            for (ix, (title, note, lines)) in sections.into_iter().enumerate() {
                let said = format!("{title}: {}", lines.join("; "));
                found = found.child(
                    v_flex()
                        .id(SharedString::from(format!("updated-{ix}")))
                        .test_support()
                        .aria_label(said)
                        .gap_1()
                        .child(div().text_sm().font_weight(FontWeight::SEMIBOLD).child(title))
                        .children(note.map(|note| div().text_xs().text_color(theme.muted_foreground).child(note)))
                        .children(lines.into_iter().map(|line| div().text_sm().child(line))),
                );
            }
            fields = fields.child(found);
            if !answer.plain.is_empty() {
                let new = answer.plain.iter().filter(|one| one.new).count();
                let said = format!("{} folder(s) here are not nodes{}.", answer.plain.len(), if new == 0 { String::new() } else { format!(", {new} of them new") });
                // The folders of the node that was compared, or of the whole tree.
                let scope = answer.node.as_ref().and_then(|node| node.folder.as_ref().map(|dir| worktrail_view::sheets::AdoptScope { path: node.path.clone(), dir: dir.clone(), title: node.title.clone() }));
                fields = fields.child(div().id("updated-plain").test_support().aria_label(said.clone()).text_sm().text_color(theme.muted_foreground).child(said)).child(h_flex().child(
                    Button::new("updated-choose").ghost().small().label("Choose Among Its Folders…").on_click(cx.listener(move |this, _, _, _| {
                        let sheet = scope.clone().map_or(ActiveSheet::Adopt, ActiveSheet::AdoptUnder);
                        this.run(move |model| model.set_sheet(Some(sheet)));
                    })),
                ));
            }
        }
        if let Some(folders) = &form.folders {
            if matches!(form.sheet, Asked::Sheet(ActiveSheet::Adopt)) {
                // Folders from elsewhere on the disk: the sheet goes, the folder chooser comes.
                fields = fields.child(h_flex().child(Button::new("folders-collections").ghost().small().label("Add Project Collections From Disk…").on_click(cx.listener(|this, _, _, cx| {
                    this.run(|model| model.set_sheet(None));
                    this.choose_top_folders(cx);
                }))));
            }
            fields = fields.child(div().h(px(420.)).child(folders.clone()));
            yes = folders.read(cx).scan().action().to_string();
        }
        if let Some(prompts) = &form.prompts {
            fields = fields
                .child(div().h(px(380.)).border_1().border_color(theme.border).rounded_md().child(prompts.clone()))
                .child(h_flex().child(Button::new("form-app-settings").ghost().small().label("Application Settings…").on_click(|_, window, cx| window.dispatch_action(Box::new(crate::keys::OpenSettings), cx))));
        }
        let wide = matches!(form.sheet, Asked::Local(Local::Gather(_) | Local::Collect(_) | Local::Disclaimers(_))) || form.prompts.is_some() || form.linking.is_some() || form.folders.is_some() || form.review.is_some();
        let only_done = form.prompts.is_some() || matches!(form.sheet, Asked::Sheet(ActiveSheet::Updated(_)));
        Some(
            div()
                .id("form")
                .when_some(form.keys.as_ref(), |sheet, keys| sheet.track_focus(keys))
                .absolute()
                .inset_0()
                .flex()
                .items_center()
                .justify_center()
                .bg(gpui_kit::black().opacity(0.35))
                .occlude()
                .child(
                    v_flex()
                        .w(px(if wide { 720. } else { 480. }))
                        .p_4()
                        .gap_3()
                        .rounded_lg()
                        .border_1()
                        .border_color(theme.border)
                        .bg(theme.background)
                        .shadow_lg()
                        .child(div().id("form-title").test_support().aria_label(title.clone()).font_weight(FontWeight::SEMIBOLD).child(title))
                        .child(fields)
                        // What the model refused is said here, in front, where the name is corrected.
                        .children(self.view.error_message.clone().map(|message| div().id("form-problem").test_support().aria_label(message.clone()).text_sm().text_color(theme.danger).child(message)))
                        .child(
                            h_flex()
                                .justify_end()
                                .gap_2()
                                .when(!only_done, |line| line.child(Button::new("form-no").label("Cancel").on_click(cx.listener(|this, _, _, _| this.cancel_form()))))
                                .child(Button::new("form-yes").primary().label(yes).disabled(!able).on_click(cx.listener(|this, _, _, cx| this.submit_form(cx)))),
                        ),
                )
                .into_any_element(),
        )
    }
}
