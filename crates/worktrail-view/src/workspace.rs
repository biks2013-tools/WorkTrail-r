//! Port of app/Sources/worktree-app/AppModel.swift: everything one window shows, and every read and change it
//! asks of the tool. One `Workspace` per main window; what is one for the application is in `Desk`.
//!
//! The methods are plain blocking calls (the application runs them on the window's `Worker`); what is drawn is
//! read with `view()`, an owned copy, and `Watcher::changed` says when to read it again. Nothing here opens a
//! file, a panel or a window: what upstream did through AppKit is returned to the caller (`Open`), which does it.

use crate::commands::{Call, Commands, Error, Step, read};
use crate::desk::Desk;
use crate::document_view::{DocumentView, MailSelection};
use crate::explorer::{self, Arrow, Shown, VisibleRow};
use crate::memory::{Store, ViewMemory};
use crate::models::*;
use crate::pages::StoryRequest;
use crate::paste::{self, ClipboardHolds};
use crate::places;
use crate::sheets::*;
use jiff::{Timestamp, tz::TimeZone};
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use std::collections::BTreeSet;
use std::path::Path;
use std::sync::{Arc, Mutex, MutexGuard, Weak};

/// Told when what the window shows changed.
pub trait Watcher: Send + Sync {
    fn changed(&self);
}

/// Something for the application to open: the view logic decides what, the application does it.
#[derive(Debug, Clone, PartialEq)]
pub enum Open {
    File(String),
    Finder(String),
    Link(String),
    /// A program to start with these arguments and leave running (a terminal the user set up).
    Program { command: String, arguments: Vec<String> },
}

/// What the window shows. An owned copy is given to the drawing side.
#[derive(Debug, Clone, Default)]
pub struct View {
    /// The tree's folder does not have its marker yet (`init` was never run).
    pub needs_init: bool,
    /// The tool has no folder for the tree (the root setting is not set): its message.
    pub needs_root: Option<String>,
    /// The tool cannot work as it is set up (a setting other than the tree's folder): its message.
    pub config_error: Option<String>,
    pub pending_root: Option<PendingRoot>,
    pub pending_top: Option<PendingTop>,
    pub root_path: String,
    pub roots: Vec<TreeItem>,
    /// The closed nodes of the tree; remembered per tree folder.
    pub collapsed: BTreeSet<String>,
    /// The nodes whose History is open ("" is the top level); remembered per tree folder.
    pub history_open: BTreeSet<String>,
    pub selection: Option<String>,
    /// The node the "Add Emails" window adds to; it stays when another node is selected meanwhile.
    pub email_target: Option<TreeItem>,
    pub detail: Option<NodeDetail>,
    pub notes: String,
    pub documents: Vec<SavedDocument>,
    pub document_folders: Vec<DocumentFolder>,
    pub files: Vec<CaseFile>,
    pub meetings: Vec<LinkedMeeting>,
    pub emails: Vec<SavedEmail>,
    pub attachments: Vec<SavedAttachment>,
    pub attachment_proposals: Vec<AttachmentProposal>,
    pub mail_folders: Vec<MailFolder>,
    pub include_subnodes: bool,
    pub tab: DetailTab,
    /// An email (its id) the Emails tab is to open its folder and conversation for and select.
    pub email_to_show: Option<String>,
    /// A version of a document to open the page of workstreams on (asked from the story's page).
    pub version_to_show: Option<String>,
    /// An email shown over the page of the narrative, without leaving it.
    pub story_email: Option<String>,
    pub file_to_show: Option<String>,
    pub attachment_to_show: Option<String>,
    pub search_text: String,
    pub search_transcripts: bool,
    pub hits: Option<Vec<SearchHit>>,
    pub assistant_placement: AssistantPlacement,
    pub viewing: Option<DocumentView>,
    pub mail_selection: Option<MailSelection>,
    pub sheet: Option<ActiveSheet>,
    pub pending_removal: Option<TreeItem>,
    pub pending_trash: Option<TrashRequest>,
    pub error_message: Option<String>,
    /// How many changes are in progress.
    pub working: usize,
    /// How far a run on the mailbox is, while it goes (none otherwise); it stops a second start.
    pub gathering: Option<String>,
    /// The tree folder whose closed nodes `collapsed` holds; none while another tree is being opened.
    collapsed_root: Option<String>,
    refresh_wanted: bool,
    refreshing: bool,
    start_on: Option<String>,
}

/// How many emails a search in the add-email window brings at most (the tool searches further back to reach it).
pub const MAILBOX_SEARCH_SIZE: usize = 500;

/// What a progress line of a run on the mailbox says, for the user.
pub fn gather_status(step: &Step) -> String {
    match step.step.as_str() {
        "folder" => "Reading the mailbox folder…".to_string(),
        "find" => format!("Finding the emails in the mailbox… {} of {}", step.done, step.total),
        "search" => format!("Looking for emails that were moved… {} of {}", step.done, step.total),
        "save" if step.done < step.total => format!("Saving emails from the mailbox folder… {} of {}", step.done, step.total),
        "save" => format!("Saved {} email(s)", step.done),
        "move" if step.done < step.total => format!("Moving {} email(s)…", step.total),
        "move" => format!("Moved {} email(s)", step.done),
        _ => "Working…".to_string(),
    }
}

/// The lists of several nodes at once: each command is run for the things of one node. In the order the nodes
/// first appear (upstream's dictionary had no order; the outcome is the same).
fn by_node<T>(items: &[T], node: impl Fn(&T) -> &str) -> Vec<(String, Vec<&T>)> {
    let mut out: Vec<(String, Vec<&T>)> = Vec::new();
    for item in items {
        match out.iter_mut().find(|(known, _)| known == node(item)) {
            Some((_, group)) => group.push(item),
            None => out.push((node(item).to_string(), vec![item])),
        }
    }
    out
}

fn at(id: &str) -> String {
    format!("@{id}")
}

fn words<S: AsRef<str>>(parts: impl IntoIterator<Item = S>) -> Vec<String> {
    parts.into_iter().map(|part| part.as_ref().to_string()).collect()
}

/// The commands of one window, with the flags the application was started with on every call.
pub struct Runner {
    commands: Arc<dyn Commands>,
    fixed: Vec<String>,
}

impl Runner {
    fn full(&self, mut call: Call) -> Call {
        call.arguments.extend(self.fixed.iter().cloned());
        call
    }

    pub fn call(&self, arguments: Vec<String>) -> Result<Value, Error> {
        self.commands.run(&self.full(Call::new(arguments)))
    }

    pub fn with_input(&self, arguments: Vec<String>, input: &str) -> Result<Value, Error> {
        self.commands.run(&self.full(Call::new(arguments).input(input)))
    }

    pub fn json<T: DeserializeOwned>(&self, arguments: Vec<String>) -> Result<T, Error> {
        read(&*self.commands, &self.full(Call::new(arguments)))
    }

    fn told<T: DeserializeOwned>(&self, arguments: Vec<String>, told: crate::commands::Told) -> Result<T, Error> {
        read(&*self.commands, &self.full(Call::new(arguments).told(told)))
    }
}

pub struct Workspace {
    /// The window this is the model of.
    pub id: String,
    commands: Arc<dyn Commands>,
    desk: Weak<Desk>,
    memory: ViewMemory<Arc<dyn Store>>,
    view: Mutex<View>,
    watcher: Mutex<Option<Arc<dyn Watcher>>>,
}

impl Workspace {
    pub(crate) fn new(id: &str, commands: Arc<dyn Commands>, desk: Weak<Desk>, store: Arc<dyn Store>, start_on: Option<String>) -> Workspace {
        Workspace { id: id.to_string(), commands, desk, memory: ViewMemory::new(store), view: Mutex::new(View { start_on, ..View::default() }), watcher: Mutex::new(None) }
    }

    pub fn watch(&self, watcher: Arc<dyn Watcher>) {
        *self.watcher.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(watcher);
    }

    fn state(&self) -> MutexGuard<'_, View> {
        self.view.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn notify(&self) {
        let watcher = self.watcher.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).clone();
        if let Some(watcher) = watcher {
            watcher.changed();
        }
    }

    /// Changes what is shown and says so.
    fn set<T>(&self, change: impl FnOnce(&mut View) -> T) -> T {
        let out = change(&mut self.state());
        self.notify();
        out
    }

    /// What the window shows now.
    pub fn view(&self) -> View {
        self.state().clone()
    }

    fn desk(&self) -> Option<Arc<Desk>> {
        self.desk.upgrade()
    }

    fn runner(&self) -> Runner {
        Runner { commands: self.commands.clone(), fixed: self.desk().map(|desk| desk.arguments()).unwrap_or_default() }
    }

    /// Hidden nodes, files, emails, and workstreams and versions are shown too (dimmed). One for the application.
    pub fn show_hidden(&self) -> bool {
        self.desk().is_some_and(|desk| desk.show_hidden())
    }

    pub fn set_show_hidden(&self, shown: bool) {
        if let Some(desk) = self.desk() {
            desk.set_show_hidden(shown);
        }
    }

    fn fail(&self, error: &Error) {
        self.set(|view| view.error_message = Some(error.message.clone()));
    }

    fn remember(&self, result: Result<(), crate::memory::StoreError>) {
        if let Err(problem) = result {
            self.set(|view| view.error_message = Some(format!("What the window remembers could not be kept: {problem}")));
        }
    }

    // What the Project Explorer shows.

    fn shown(&self, view: &View) -> Shown {
        Shown { collapsed: view.collapsed.clone(), history_open: view.history_open.clone(), show_hidden: self.show_hidden() }
    }

    pub fn visible_rows(&self) -> Vec<VisibleRow> {
        let view = self.state();
        explorer::visible_rows(&view.roots, &self.shown(&view))
    }

    pub fn selected_item(&self) -> Option<TreeItem> {
        let view = self.state();
        view.selection.as_deref().and_then(|id| explorer::find(&view.roots, id)).cloned()
    }

    /// The node's folder on disk.
    pub fn folder(&self, item: &TreeItem) -> String {
        item.folder.clone().unwrap_or_else(|| format!("{}/{}", self.state().root_path, item.path))
    }

    fn save_collapsed(&self, view: &View) -> Result<(), crate::memory::StoreError> {
        match &view.collapsed_root {
            Some(root) => self.memory.save_set(&view.collapsed, &ViewMemory::<Arc<dyn Store>>::key("tree.closed", root)),
            None => Ok(()),
        }
    }

    fn save_history(&self, view: &View) -> Result<(), crate::memory::StoreError> {
        match &view.collapsed_root {
            Some(root) => self.memory.save_set(&view.history_open, &ViewMemory::<Arc<dyn Store>>::key("tree.history", root)),
            None => Ok(()),
        }
    }

    /// Closes a node of the list or opens it; remembered per tree folder.
    pub fn set_collapsed(&self, id: &str, closed: bool) {
        let kept = self.set(|view| {
            let changed = if closed { view.collapsed.insert(id.to_string()) } else { view.collapsed.remove(id) };
            if changed { self.save_collapsed(view) } else { Ok(()) }
        });
        self.remember(kept);
    }

    /// Opens the History under a node ("" is the top level) or closes it.
    pub fn set_history_open(&self, id: &str, open: bool) {
        let kept = self.set(|view| {
            let changed = if open { view.history_open.insert(id.to_string()) } else { view.history_open.remove(id) };
            if changed { self.save_history(view) } else { Ok(()) }
        });
        self.remember(kept);
    }

    /// Selects a node (none: nothing) and reads what its sections show. The assistant follows the window it is
    /// shown in.
    pub fn select(&self, id: Option<&str>) {
        self.set(|view| view.selection = id.map(str::to_string));
        self.follow();
        self.load_selection();
    }

    fn follow(&self) {
        if let Some(desk) = self.desk()
            && desk.assistant_owner().as_deref() == Some(self.id.as_str())
        {
            desk.assistant().set_focus(self.selected_item().as_ref());
        }
    }

    /// The node before or after the selected one among the rows shown (the menu's Previous / Next Node).
    pub fn select_node(&self, by: i64) {
        let rows = self.visible_rows();
        let selection = self.state().selection.clone();
        if let Some(next) = explorer::step(&rows, selection.as_deref(), by) {
            self.select(Some(&next));
        }
    }

    /// Closes or opens the selected node with the arrow keys; left on a closed one (or a leaf) goes to the node
    /// above it. False when the key does nothing here.
    pub fn arrow(&self, left: bool) -> bool {
        let found = {
            let view = self.state();
            explorer::arrow(&view.roots, &view.collapsed, view.selection.as_deref(), left)
        };
        match found {
            Arrow::Nothing => return false,
            Arrow::Close(id) => self.set_collapsed(&id, true),
            Arrow::Open(id) => self.set_collapsed(&id, false),
            Arrow::Select(id) => self.select(Some(&id)),
        }
        true
    }

    /// Selects a node and opens the nodes above it.
    pub fn reveal(&self, id: &str) {
        let kept = self.set(|view| {
            let mut changed = false;
            for above in explorer::above(&view.roots, id) {
                changed |= view.collapsed.remove(&above);
            }
            if changed { self.save_collapsed(view) } else { Ok(()) }
        });
        self.remember(kept);
        self.select(Some(id));
    }

    pub fn node_id(&self, path: &str) -> Option<String> {
        explorer::node_id(&self.state().roots, path)
    }

    // Loading.

    /// Reads the tree for the first time (and again after the settings were saved).
    pub fn start(&self) {
        if let Some(desk) = self.desk() {
            desk.assistant().configure();
            let shown = self.state().assistant_placement != AssistantPlacement::Hidden;
            // The assistant may have been shown before the settings were read: its start then waited for them.
            if shown && desk.assistant_owner().as_deref() == Some(self.id.as_str()) {
                desk.assistant().start();
                desk.assistant().set_focus(self.selected_item().as_ref());
            }
        }
        self.reload_tree();
        let node = self.state().start_on.take();
        if let Some(node) = node
            && explorer::find(&self.state().roots, &node).is_some()
        {
            self.reveal(&node);
        }
    }

    /// The assistant's conversation was moved to another node (none: the whole tree): this window, where it is
    /// shown, selects it.
    pub fn assistant_moved(&self, id: Option<&str>) {
        let same = self.set(|view| {
            view.hits = None;
            view.selection.as_deref() == id
        });
        if same { self.follow() } else { self.select(id) }
    }

    pub fn reload_tree(&self) {
        let runner = self.runner();
        match runner.json::<TreeAnswer>(words(["tree", "--json"])) {
            Ok(answer) => {
                self.set(|view| {
                    view.root_path = answer.root.clone();
                    view.roots = answer.children;
                    if view.collapsed_root.as_deref() != Some(answer.root.as_str()) {
                        view.collapsed = self.memory.set(&ViewMemory::<Arc<dyn Store>>::key("tree.closed", &answer.root));
                        view.history_open = self.memory.set(&ViewMemory::<Arc<dyn Store>>::key("tree.history", &answer.root));
                        view.collapsed_root = Some(answer.root);
                    }
                    view.needs_init = false;
                    view.needs_root = None;
                    view.config_error = None;
                    if let Some(selection) = &view.selection
                        && explorer::find(&view.roots, selection).is_none()
                    {
                        view.selection = None;
                    }
                });
            }
            Err(error) if error.kind == "not-initialised" => {
                // The tree cannot say where it is yet; the scan of the configured folder can.
                let scanned = runner.json::<ScanAnswer>(words(["scan", "--depth", "1"])).ok();
                self.set(|view| {
                    view.needs_init = true;
                    view.needs_root = None;
                    view.config_error = None;
                    view.error_message = None;
                    if let Some(scanned) = scanned {
                        view.root_path = scanned.folder;
                    }
                });
            }
            Err(error) if error.kind == "config" && error.message.contains(worktrail_core::brand::ENV_PREFIX) && error.message.contains("ROOT") => {
                self.set(|view| {
                    view.needs_root = Some(error.message.clone());
                    view.config_error = None;
                });
            }
            Err(error) if error.kind == "config" => self.set(|view| view.config_error = Some(error.message.clone())),
            Err(error) => self.fail(&error),
        }
    }

    pub fn create_root(&self) -> bool {
        self.change(|runner| runner.call(words(["init"])).map(drop))
    }

    /// Reads the tree and the selected node again, after a change made here or when the user asks; the
    /// application's other windows then read them too.
    pub fn refresh(&self) {
        self.reload_tree();
        self.load_selection();
        if let Some(desk) = self.desk() {
            desk.changed(Some(&self.id));
        }
    }

    /// Reads again because something was changed elsewhere (another window, the assistant). Several changes in a
    /// row lead to one reading after the other, never to several at once: a call that finds a reading in progress
    /// only asks for one more and returns.
    pub fn refresh_soon(&self) {
        {
            let mut view = self.state();
            view.refresh_wanted = true;
            if view.refreshing {
                return;
            }
            view.refreshing = true;
        }
        loop {
            {
                let mut view = self.state();
                if !view.refresh_wanted {
                    view.refreshing = false;
                    break;
                }
                view.refresh_wanted = false;
            }
            self.reload_tree();
            self.load_selection();
        }
    }

    /// Loads what the detail pane shows for the selected node. Each part is loaded on its own, so a part that
    /// fails (meetings without a meetings folder, for example) does not empty the others.
    pub fn load_selection(&self) {
        let (id, deep) = {
            let view = self.state();
            (view.selection.clone(), view.include_subnodes)
        };
        let Some(id) = id else {
            self.set(|view| view.detail = None);
            return;
        };
        let runner = self.runner();
        let node = at(&id);
        let list = |command: &[&str]| {
            let mut arguments = words(command);
            arguments.push(node.clone());
            if deep {
                arguments.push("--recursive".to_string());
            }
            arguments
        };
        let own = |command: &[&str]| {
            let mut arguments = words(command);
            arguments.push(node.clone());
            arguments
        };
        let detail = runner.json::<NodeDetail>(own(&["node", "show"]));
        let notes = runner.json::<NotesAnswer>(own(&["note", "show"]));
        let documents = runner.json::<Vec<SavedDocument>>(list(&["doc", "list"]));
        let meetings = runner.json::<Vec<LinkedMeeting>>(list(&["meeting", "list"]));
        let emails = runner.json::<Vec<SavedEmail>>(list(&["email", "list"]));
        let attachments = runner.json::<Vec<SavedAttachment>>(list(&["attachment", "list"]));
        let review = runner.json::<AttachmentReview>(list(&["attachment", "review"]));
        let files = runner.json::<Vec<CaseFile>>(own(&["file", "list"]));
        let folders = runner.json::<Vec<MailFolder>>(own(&["email", "folder", "list"]));
        let document_folders = runner.json::<Vec<DocumentFolder>>(own(&["doc", "folder", "list"]));
        // The first problem is shown, in upstream's order; the review's and the two lists of folders' own are not.
        let problem = [folders.as_ref().err(), detail.as_ref().err(), notes.as_ref().err(), meetings.as_ref().err(), emails.as_ref().err(), attachments.as_ref().err(), documents.as_ref().err()].into_iter().flatten().next().map(|error| error.message.clone());
        self.set(|view| {
            // The answer of a node the user has left since is not shown.
            if view.selection.as_deref() != Some(id.as_str()) {
                return;
            }
            view.detail = detail.ok();
            view.notes = notes.map(|notes| notes.text).unwrap_or_default();
            view.meetings = meetings.unwrap_or_default();
            let mut sorted = emails.unwrap_or_default();
            // Newest first; the text of the time is compared, as upstream.
            sorted.sort_by(|a, b| b.sent.as_deref().unwrap_or("").cmp(a.sent.as_deref().unwrap_or("")));
            view.emails = sorted;
            view.attachments = attachments.unwrap_or_default();
            view.attachment_proposals = review.map(|review| review.proposals).unwrap_or_default();
            view.documents = documents.unwrap_or_default();
            view.document_folders = document_folders.unwrap_or_default();
            view.files = files.unwrap_or_default();
            view.mail_folders = folders.unwrap_or_default();
            if problem.is_some() {
                view.error_message = problem;
            }
        });
    }

    /// Runs a change through the tool, then reads again. A failure is shown, never swallowed.
    pub fn change(&self, work: impl FnOnce(&Runner) -> Result<(), Error>) -> bool {
        self.set(|view| view.working += 1);
        let result = work(&self.runner());
        if let Err(error) = &result {
            self.set(|view| view.error_message = Some(error.message.clone()));
        }
        self.refresh();
        self.set(|view| view.working -= 1);
        result.is_ok()
    }

    /// A read that shows its failure and gives nothing then.
    fn ask<T: DeserializeOwned>(&self, arguments: Vec<String>) -> Option<T> {
        match self.runner().json(arguments) {
            Ok(answer) => Some(answer),
            Err(error) => {
                self.fail(&error);
                None
            }
        }
    }

    /// A call that shows its failure.
    fn tell(&self, arguments: Vec<String>) -> bool {
        match self.runner().call(arguments) {
            Ok(_) => true,
            Err(error) => {
                self.fail(&error);
                false
            }
        }
    }

    // The tree's folder.

    /// A folder the user chose for the tree. One that a cloud service syncs waits for the user's yes
    /// (`pending_root`, then `use_root`); the tree holds copies of work correspondence.
    pub fn offer_root(&self, path: &str, home: &str) {
        match places::sync_service(path, home) {
            Some(service) => self.set(|view| view.pending_root = Some(PendingRoot { path: path.to_string(), service })),
            None => self.use_root(path),
        }
    }

    /// Writes the folder as the tree's folder in the tool's settings and shows it in every window. A folder that
    /// is not a tree yet opens the list of its folders to choose from.
    pub fn use_root(&self, path: &str) {
        self.set(|view| view.pending_root = None);
        let name = format!("{}ROOT", worktrail_core::brand::ENV_PREFIX);
        if let Err(error) = self.runner().call(words(["config", "set", &name, path])) {
            self.set(|view| view.error_message = Some(format!("The folder could not be saved in the settings: {}", error.message)));
            return;
        }
        // The folder is one for the application: every window shows the new tree, and the assistant starts over.
        match self.desk() {
            Some(desk) => desk.root_changed(path),
            None => self.show_root(path),
        }
        self.set(|view| {
            if view.needs_init || view.roots.is_empty() {
                view.sheet = Some(ActiveSheet::Adopt);
            }
        });
    }

    /// Shows the tree of another folder, after it became the tree's folder (in this window or in another).
    pub fn show_root(&self, path: &str) {
        self.set(|view| {
            view.selection = None;
            view.detail = None;
            view.hits = None;
            view.search_text.clear();
            view.collapsed_root = None;
            view.collapsed.clear();
            view.roots.clear();
            view.root_path = path.to_string();
        });
        self.reload_tree();
    }

    /// The folders of the tree, or those under one folder, as `scan` gives them.
    pub fn scan(&self, folder: Option<&str>, depth: usize) -> Result<ScanAnswer, Error> {
        let mut arguments = words(["scan"]);
        arguments.extend(folder.map(str::to_string));
        arguments.extend(words(["--depth", &depth.to_string()]));
        let answer: ScanAnswer = self.runner().json(arguments)?;
        if folder.is_none() {
            self.set(|view| view.root_path = answer.folder.clone());
        }
        Ok(answer)
    }

    /// Brings a node (or, with none, the whole tree) up to date with folders that were changed outside, and shows
    /// what it found.
    pub fn update_from_disk(&self, item: Option<&TreeItem>) {
        let mut answer = None;
        self.change(|runner| {
            let mut arguments = words(["refresh"]);
            arguments.extend(item.map(|item| at(&item.id)));
            answer = Some(runner.json::<RefreshAnswer>(arguments)?);
            Ok(())
        });
        if let Some(answer) = answer {
            if let Some(item) = item {
                self.set_collapsed(&item.id, false);
            }
            self.set(|view| view.sheet = Some(ActiveSheet::Updated(answer)));
        }
    }

    /// Opens the list of the folders under a node again, to add more of them to the tree.
    pub fn add_folders_inside(&self, item: &TreeItem) {
        let scope = AdoptScope { path: item.path.clone(), dir: self.folder(item), title: item.title.clone() };
        self.set(|view| view.sheet = Some(ActiveSheet::AdoptUnder(scope)));
    }

    // Project collections from anywhere.

    /// Folders chosen in the panel or dropped on the list: synced ones wait for a yes (`pending_top`, then
    /// `add_top_folders`).
    pub fn offer_top_folders(&self, paths: &[String], home: &str) {
        if paths.is_empty() {
            return;
        }
        let synced: Vec<String> = paths.iter().filter_map(|path| places::sync_service(path, home).map(|service| format!("{path} ({service})"))).collect();
        if synced.is_empty() {
            self.add_top_folders(paths);
        } else {
            self.set(|view| view.pending_top = Some(PendingTop { paths: paths.to_vec(), synced }));
        }
    }

    /// Adds the folders one by one, so one that cannot be added does not stop the others; then offers what is
    /// inside them.
    pub fn add_top_folders(&self, paths: &[String]) {
        self.set(|view| {
            view.pending_top = None;
            view.working += 1;
        });
        let runner = self.runner();
        let mut problems = Vec::new();
        let mut added = 0;
        for path in paths {
            match runner.call(words(["top", "add", path, "--kind", NodeKind::Folder.id()])) {
                Ok(_) => added += 1,
                Err(error) => problems.push(error.message),
            }
        }
        self.set(|view| view.working -= 1);
        self.refresh();
        self.set(|view| {
            if !problems.is_empty() {
                view.error_message = Some(problems.join("\n"));
            }
            if added > 0 {
                view.sheet = Some(ActiveSheet::Adopt);
            }
        });
    }

    fn deselect_within(&self, items: &[&TreeItem]) {
        self.set(|view| {
            if let Some(selection) = &view.selection
                && items.iter().any(|item| explorer::holds(item, selection))
            {
                view.selection = None;
            }
        });
    }

    /// Takes a project collection whose folder is elsewhere out of the tree; the folder is not touched.
    pub fn remove_top_folder(&self, item: &TreeItem) -> bool {
        self.deselect_within(&[item]);
        self.change(|runner| runner.call(words(["top", "remove", &at(&item.id)])).map(drop))
    }

    /// What the folder list decided: nodes that leave the tree first (their folders stay), then folders that
    /// become nodes. `release`: the node's id and whether its folder is outside the tree's.
    pub fn apply_folders(&self, add: &[(String, NodeKind)], release: &[(String, bool)]) -> bool {
        let leaving: Vec<TreeItem> = {
            let view = self.state();
            release.iter().filter_map(|(id, _)| explorer::find(&view.roots, id).cloned()).collect()
        };
        self.deselect_within(&leaving.iter().collect::<Vec<_>>());
        self.change(|runner| {
            for (id, external) in release {
                runner.call(if *external { words(["top", "remove", &at(id)]) } else { words(["node", "release", &at(id)]) })?;
            }
            if !add.is_empty() {
                runner.call(adopt_arguments(add))?;
            }
            Ok(())
        })
    }

    pub fn adopt(&self, chosen: &[(String, NodeKind)]) -> bool {
        self.change(|runner| runner.call(adopt_arguments(chosen)).map(drop))
    }

    // Nodes.

    pub fn add_node(&self, parent: Option<&TreeItem>, title: &str, kind: NodeKind, status: &str) -> bool {
        let mut created: Option<NodeSummary> = None;
        let done = self.change(|runner| {
            let mut arguments = words(["node", "add", &parent.map_or_else(|| "/".to_string(), |parent| at(&parent.id)), title, "--kind", kind.id()]);
            if !status.is_empty() {
                arguments.extend(words(["--status", status]));
            }
            created = Some(runner.json(arguments)?);
            Ok(())
        });
        if let Some(created) = created {
            if let Some(parent) = parent {
                self.set_collapsed(&parent.id, false);
            }
            self.select(Some(&created.id));
        }
        done
    }

    pub fn rename(&self, item: &TreeItem, title: &str) -> bool {
        self.change(|runner| runner.call(words(["node", "rename", &at(&item.id), title])).map(drop))
    }

    pub fn move_node(&self, item: &TreeItem, under: Option<&TreeItem>) -> bool {
        self.change(|runner| runner.call(words(["node", "move", &at(&item.id), &under.map_or_else(|| "/".to_string(), |parent| at(&parent.id))])).map(drop))
    }

    /// Moves a node to the tree's trash, after the user's yes (`pending_removal`).
    pub fn remove(&self, item: &TreeItem) -> bool {
        self.set(|view| {
            view.pending_removal = None;
            if view.selection.as_deref() == Some(item.id.as_str()) {
                view.selection = None;
            }
        });
        self.change(|runner| runner.call(words(["node", "remove", &at(&item.id), "--confirm"])).map(drop))
    }

    /// `node set` on the selected node with these options.
    pub fn set_node(&self, arguments: &[String]) -> bool {
        let Some(id) = self.state().selection.clone() else { return false };
        self.change(|runner| {
            let mut all = words(["node", "set", &at(&id)]);
            all.extend(arguments.iter().cloned());
            runner.call(all).map(drop)
        })
    }

    /// Puts a node in the History of the node above it, or takes it out. Nothing moves on disk.
    pub fn archive(&self, item: &TreeItem, archived: bool) -> bool {
        self.change(|runner| runner.call(words(["node", if archived { "archive" } else { "unarchive" }, &at(&item.id)])).map(drop))
    }

    pub fn can_move(&self, item: &TreeItem, by: i64) -> bool {
        explorer::can_move(&self.state().roots, item, by, self.show_hidden())
    }

    /// Moves `item` one place up or down among the nodes beside it (`node order`).
    pub fn move_by(&self, item: &TreeItem, by: i64) -> bool {
        let order = explorer::moved(&self.state().roots, item, by, self.show_hidden());
        order.is_some_and(|order| self.change(|runner| runner.call(order.arguments()).map(drop)))
    }

    /// A row of the list was dragged to another place.
    pub fn move_row(&self, from: usize, to: usize) -> bool {
        let order = {
            let view = self.state();
            explorer::dragged(&view.roots, &self.shown(&view), from, to)
        };
        order.is_some_and(|order| self.change(|runner| runner.call(order.arguments()).map(drop)))
    }

    /// Hides a node (with what is under it) from the tree, or shows it again.
    pub fn hide(&self, item: &TreeItem, hidden: bool) -> bool {
        // What is selected would stay on screen with no row for it.
        if hidden && !self.show_hidden() {
            self.deselect_within(&[item]);
        }
        self.change(|runner| runner.call(words(["node", if hidden { "hide" } else { "unhide" }, &at(&item.id)])).map(drop))
    }

    fn selected(&self) -> Option<String> {
        self.state().selection.clone()
    }

    /// The selected node as the commands name it; "@" alone when none is (the tool then refuses, and says so).
    fn selected_node(&self) -> String {
        at(self.selected().as_deref().unwrap_or(""))
    }

    fn detail_id(&self) -> Option<String> {
        self.state().detail.as_ref().map(|detail| detail.id.clone())
    }

    pub fn add_note(&self, text: &str) -> bool {
        let Some(id) = self.selected() else { return false };
        self.change(|runner| runner.with_input(words(["note", "add", &at(&id), "-"]), text).map(drop))
    }

    // The node's mailbox folder.

    /// Sets (or with none clears) the mailbox folder that gathers a node's emails. Gives the error back, for the
    /// sheet to show it.
    pub fn set_mailbox_folder(&self, folder: Option<&str>, node: &str) -> Option<String> {
        self.set(|view| view.working += 1);
        let mut arguments = words(["email", "inbox", &at(node)]);
        arguments.extend(folder.map_or_else(|| words(["--clear"]), |folder| words(["--set", folder])));
        let result = self.runner().call(arguments);
        if result.is_ok() {
            self.refresh();
        }
        self.set(|view| view.working -= 1);
        result.err().map(|error| error.message)
    }

    /// Shows the selected node's mailbox folder in the mail application.
    pub fn open_mailbox_folder(&self) -> bool {
        let Some(id) = self.selected() else { return false };
        self.tell(words(["email", "inbox", &at(&id), "--open"]))
    }

    pub fn mailbox_folders(&self) -> Result<Vec<MailboxFolder>, Error> {
        self.runner().json(words(["email", "folders"]))
    }

    fn gather(self: &Arc<Self>, confirm: bool, only: &[String]) -> Result<Option<GatherAnswer>, Error> {
        let Some(id) = self.selected() else { return Ok(None) };
        let free = self.set(|view| {
            let free = view.gathering.is_none();
            if free {
                view.gathering = Some("Reading the mailbox folder…".to_string());
            }
            free
        });
        if !free {
            return Ok(None);
        }
        let mut arguments = words(["email", "gather", &at(&id), "--progress"]);
        if confirm {
            arguments.push("--confirm".to_string());
        }
        for key in only {
            arguments.extend(words(["--only", key]));
        }
        let result = self.runner().told(arguments, self.mailbox_progress());
        self.set(|view| view.gathering = None);
        result.map(Some)
    }

    fn mailbox_progress(self: &Arc<Self>) -> crate::commands::Told {
        let window = Arc::downgrade(self);
        Arc::new(move |step: Step| {
            if let Some(window) = window.upgrade() {
                window.set(|view| {
                    if view.gathering.is_some() {
                        view.gathering = Some(gather_status(&step));
                    }
                });
            }
        })
    }

    /// What `email gather` would move into the selected node's mailbox folder; none after an error (shown) or
    /// while another run on the mailbox is going.
    pub fn gather_plan(self: &Arc<Self>) -> Option<GatherAnswer> {
        self.set(|view| view.working += 1);
        let result = self.gather(false, &[]);
        self.set(|view| view.working -= 1);
        match result {
            Ok(answer) => answer,
            Err(error) => {
                self.fail(&error);
                None
            }
        }
    }

    /// Moves emails of the selected node into its mailbox folder: the ones chosen among those the plan listed.
    pub fn gather_mail(self: &Arc<Self>, only: &[String]) {
        if only.is_empty() {
            return;
        }
        self.set(|view| view.working += 1);
        if let Err(error) = self.gather(true, only) {
            self.fail(&error);
        }
        self.set(|view| view.working -= 1);
        self.refresh();
    }

    /// What is in the selected node's mailbox folder and not saved in the node; with `confirm`, saves it into the
    /// node. None after an error (shown) or while another run on the mailbox is going.
    pub fn collect_mail(self: &Arc<Self>, confirm: bool) -> Option<CollectAnswer> {
        let id = self.selected()?;
        let free = self.set(|view| {
            let free = view.gathering.is_none();
            if free {
                view.gathering = Some("Reading the mailbox folder…".to_string());
                view.working += 1;
            }
            free
        });
        if !free {
            return None;
        }
        let mut arguments = words(["email", "collect", &at(&id), "--progress"]);
        if confirm {
            arguments.push("--confirm".to_string());
        }
        let result: Result<CollectAnswer, Error> = self.runner().told(arguments, self.mailbox_progress());
        let answer = match result {
            Ok(answer) => {
                if !answer.failed.is_empty() {
                    let lines: Vec<String> = answer.failed.iter().take(8).map(|row| format!("• {}: {}", row.subject, row.error.as_deref().unwrap_or(""))).collect();
                    self.set(|view| view.error_message = Some(format!("{} email(s) could not be saved:\n{}", answer.failed.len(), lines.join("\n"))));
                }
                Some(answer)
            }
            Err(error) => {
                self.fail(&error);
                None
            }
        };
        self.set(|view| {
            view.gathering = None;
            view.working -= 1;
        });
        if confirm {
            self.refresh();
        }
        answer
    }

    /// Records that the selected node's emails were updated from the mailbox now.
    pub fn mark_mail_checked(&self) -> bool {
        let Some(id) = self.selected() else { return false };
        self.change(|runner| runner.call(words(["email", "checked", &at(&id)])).map(drop))
    }

    // The two pages.

    pub fn workstream_page(&self) -> Option<WorkstreamPage> {
        let id = self.detail_id()?;
        self.ask(words(["workstream", "page", &at(&id)]))
    }

    pub fn story_page(&self) -> Option<StoryPage> {
        let id = self.detail_id()?;
        self.ask(words(["story", "page", &at(&id)]))
    }

    /// Marks a saved attachment of the selected node as a document of it, or takes the mark away, asked from a
    /// link of the narrative's page; then the lists are read again.
    pub fn mark_attachment(&self, file: &str, document: bool) -> bool {
        let Some(id) = self.detail_id() else { return false };
        let done = self.tell(words(["attachment", "mark", &at(&id), file, "--as", if document { "document" } else { "none" }]));
        if done {
            self.refresh();
        }
        done
    }

    pub fn archive_attachment(&self, file: &str, archived: bool) -> bool {
        let Some(id) = self.detail_id() else { return false };
        let done = self.tell(words(["attachment", if archived { "archive" } else { "unarchive" }, &at(&id), file]));
        if done {
            self.refresh();
        }
        done
    }

    pub fn archive_document(&self, file: &str, archived: bool) -> bool {
        let Some(id) = self.detail_id() else { return false };
        let done = self.tell(words(["doc", if archived { "archive" } else { "unarchive" }, &at(&id), file]));
        if done {
            self.refresh();
        }
        done
    }

    /// Writes the selected node's narrative as one HTML file. The user chose the place; a file there is replaced
    /// (the save panel asked).
    pub fn export_story(&self, file: &str, language: Option<&str>) -> Option<StoryExport> {
        let id = self.detail_id()?;
        let mut arguments = words(["story", "export", &at(&id), "--to", file, "--overwrite"]);
        if let Some(language) = language {
            arguments.extend(words(["--language", language]));
        }
        self.ask(arguments)
    }

    /// Hides workstreams and versions of the selected node on its page of workstreams, or shows them again. The
    /// page redraws itself; another window on the same node reads again.
    pub fn hide_workstreams(&self, ids: &[String], hidden: bool) -> bool {
        let Some(id) = self.detail_id() else { return false };
        if ids.is_empty() {
            return false;
        }
        let mut arguments = words(["workstream", if hidden { "hide" } else { "unhide" }, &at(&id)]);
        arguments.extend(ids.iter().cloned());
        let done = self.tell(arguments);
        if done && let Some(desk) = self.desk() {
            desk.changed(Some(&self.id));
        }
        done
    }

    /// The pages of a file of the node shown, as pictures (`file pictures`): what a view that has no PDF drawing of
    /// its own shows. `inside` is the file's path from the node's folder. The files are the tool's, in its cache.
    pub fn page_pictures(&self, inside: &str) -> Result<Vec<String>, Error> {
        let Some(id) = self.detail_id() else { return Err(Error::not_found("No node is shown.")) };
        let answer: Value = self.runner().json(words(["file", "pictures", &at(&id), inside]))?;
        Ok(answer["pictures"].as_array().map(|pictures| pictures.iter().filter_map(|picture| picture["file"].as_str().map(str::to_string)).collect()).unwrap_or_default())
    }

    pub fn workstream_pictures(&self, version: &str, pages: &[i64]) -> Result<WorkstreamPictures, Error> {
        let Some(id) = self.detail_id() else { return Err(Error::not_found("No node is shown.")) };
        self.runner().json(words(["workstream", "pictures", &at(&id), version, "--pages", &pages.iter().map(i64::to_string).collect::<Vec<_>>().join(",")]))
    }

    /// Does what the page of the narrative asked (`pages::story_request` read it and checked it against what the
    /// page was written with). Gives what the page is to be told (`id`, `ok`), and what the application is to open.
    pub fn answer_story(&self, request: StoryRequest) -> (Option<Value>, Option<Open>) {
        let told = |reply: String, ok: bool| (Some(json!({ "id": reply, "ok": ok })), None);
        match request {
            StoryRequest::Mark { reply, file, document } => told(reply, file.is_some_and(|file| self.mark_attachment(&file, document))),
            StoryRequest::Archive { reply, file, archived } => told(reply, file.is_some_and(|file| self.archive_attachment(&file, archived))),
            StoryRequest::DocumentHistory { reply, file, archived } => told(reply, file.is_some_and(|file| self.archive_document(&file, archived))),
            StoryRequest::Hide { reply, versions, hidden } => told(reply, versions.is_some_and(|versions| self.hide_workstreams(&versions, hidden))),
            StoryRequest::Language(language) => {
                self.remember(self.memory.save_text(Some(&language), STORY_LANGUAGE_KEY));
                (None, None)
            }
            StoryRequest::Translate(request) => {
                // The words are the application's, not the page's.
                if self.state().assistant_placement == AssistantPlacement::Hidden {
                    self.toggle_assistant();
                }
                if let Some(desk) = self.desk() {
                    desk.assistant().set_draft(&request);
                }
                (None, None)
            }
            StoryRequest::Nav(kept) => {
                self.remember(self.memory.save_text(Some(&kept), STORY_NAV_KEY));
                (None, None)
            }
            StoryRequest::ShowEmail(id) => {
                // Shown over the narrative; the reader stays on its page.
                self.set(|view| view.story_email = Some(id));
                (None, None)
            }
            StoryRequest::ShowVersion(version) => {
                self.set(|view| {
                    view.version_to_show = Some(version);
                    view.tab = DetailTab::Workstreams;
                });
                (None, None)
            }
            StoryRequest::OpenFile(file) => (None, Some(Open::File(file))),
            StoryRequest::Nothing => (None, None),
        }
    }

    // Files of the node.

    /// Marks files or folders of the selected node as documents, meetings, emails or attachments; none takes the
    /// mark away.
    pub fn mark(&self, files: &[CaseFile], role: Option<FileRole>) -> bool {
        self.on_files("mark", files, &words(["--as", role.map_or("none", |role| role.id())]))
    }

    fn on_files(&self, command: &str, files: &[CaseFile], more: &[String]) -> bool {
        let Some(id) = self.selected() else { return false };
        if files.is_empty() {
            return false;
        }
        self.change(|runner| {
            let mut arguments = words(["file", command, &at(&id)]);
            arguments.extend(files.iter().map(|file| file.path.clone()));
            arguments.extend(more.iter().cloned());
            runner.call(arguments).map(drop)
        })
    }

    /// Opens the editor for the user's note on a file, folder, document, email or attachment.
    pub fn edit_note(&self, title: &str, node: &str, path: Option<&str>, note: Option<&str>) {
        let Some(path) = path else { return };
        let edit = NoteEdit { title: title.to_string(), node: node.to_string(), path: path.to_string(), text: note.unwrap_or("").to_string() };
        self.set(|view| view.sheet = Some(ActiveSheet::Note(edit)));
    }

    /// Writes the note (an empty one takes it away). The thing is named by where it is on disk.
    pub fn annotate(&self, edit: &NoteEdit, text: &str) -> bool {
        self.change(|runner| runner.call(words(["annotate", &edit.node, &edit.path, text])).map(drop))
    }

    pub fn rename_file(&self, file: &CaseFile, name: &str) -> bool {
        let Some(id) = self.selected() else { return false };
        self.change(|runner| runner.call(words(["file", "rename", &at(&id), &file.path, name])).map(drop))
    }

    pub fn make_folder(&self, path: &str) -> bool {
        let Some(id) = self.selected() else { return false };
        self.change(|runner| runner.call(words(["file", "mkdir", &at(&id), path])).map(drop))
    }

    /// Pastes what the clipboard holds (files, a picture, or text) into the files of the selected node, in one of
    /// its folders ("" is the node's own). Copies through the tool: nothing is replaced, a taken name gets a number.
    /// `temporary`: a folder that does not exist yet, for a picture or text to be written in; it is removed after.
    pub fn paste_into_files(&self, folder: &str, holds: &ClipboardHolds, temporary: &Path, now: Timestamp, zone: &TimeZone) -> bool {
        let Some(id) = self.selected() else { return false };
        self.paste(holds, temporary, now, zone, |paths| {
            let mut arguments = words(["file", "add", &at(&id)]);
            arguments.extend(paths);
            arguments.extend(words(["--to", if folder.is_empty() { "/" } else { folder }, "--keep-both"]));
            arguments
        })
    }

    /// The same among the documents of `node`, in a folder of them ("" is none).
    pub fn paste_into_documents(&self, node: &str, folder: &str, holds: &ClipboardHolds, temporary: &Path, now: Timestamp, zone: &TimeZone) -> bool {
        self.paste(holds, temporary, now, zone, |paths| {
            let mut arguments = words(["doc", "add", node]);
            arguments.extend(paths);
            if !folder.is_empty() {
                arguments.extend(words(["--folder", folder]));
            }
            arguments.push("--keep-both".to_string());
            arguments
        })
    }

    fn paste(&self, holds: &ClipboardHolds, temporary: &Path, now: Timestamp, zone: &TimeZone, command: impl FnOnce(Vec<String>) -> Vec<String>) -> bool {
        let Some(content) = paste::content(holds) else {
            self.set(|view| view.error_message = Some("The clipboard holds nothing to paste here: copy a file, a picture or some text first.".to_string()));
            return false;
        };
        let made = match paste::files(&content, now, zone, temporary) {
            Ok(made) => made,
            Err(problem) => {
                self.set(|view| view.error_message = Some(format!("What the clipboard holds could not be written to a file: {problem}")));
                return false;
            }
        };
        let paths = made.paths.iter().map(|path| path.to_string_lossy().into_owned()).collect();
        let done = self.change(|runner| runner.call(command(paths)).map(drop));
        if let Some(folder) = made.temporary {
            let _ = std::fs::remove_dir_all(folder);
        }
        done
    }

    /// Moves files or folders of the selected node into one of its folders ("" is the node's own folder).
    pub fn move_files(&self, paths: &[String], folder: &str) -> bool {
        let Some(id) = self.selected() else { return false };
        if paths.is_empty() {
            return false;
        }
        self.change(|runner| {
            let mut arguments = words(["file", "move", &at(&id)]);
            arguments.extend(paths.iter().cloned());
            arguments.extend(words(["--to", if folder.is_empty() { "/" } else { folder }]));
            runner.call(arguments).map(drop)
        })
    }

    /// Moves files or folders of the selected node to the tree's trash.
    pub fn remove_files(&self, files: &[CaseFile]) -> bool {
        self.on_files("remove", files, &words(["--confirm"]))
    }

    pub fn hide_files(&self, files: &[CaseFile], hidden: bool) -> bool {
        self.on_files(if hidden { "hide" } else { "unhide" }, files, &[])
    }

    // Prompts and the assistant's tools.

    /// Every prompt that reaches a node, or with none the application's level.
    pub fn prompts(&self, item: Option<&TreeItem>) -> Result<PromptList, Error> {
        self.runner().json(words(["prompt", "list", &item.map_or_else(|| "--app".to_string(), |item| at(&item.id))]))
    }

    /// Runs `prompt add / update / remove / on / off` at a node's level or the application's; every window's
    /// assistant panel reads its prompts again.
    pub fn change_prompts(&self, command: &str, item: Option<&TreeItem>, arguments: &[String], input: Option<&str>) -> Result<PromptList, Error> {
        let mut all = words(["prompt", command, &item.map_or_else(|| "--app".to_string(), |item| at(&item.id))]);
        all.extend(arguments.iter().cloned());
        let runner = self.runner();
        let mut call = Call::new(all);
        call.input = input.map(str::to_string);
        let list = read(&*runner.commands, &runner.full(call))?;
        if let Some(desk) = self.desk() {
            desk.prompts_edited();
        }
        Ok(list)
    }

    pub fn assistant_tools(&self) -> Result<AssistantTools, Error> {
        self.runner().json(words(["assistant", "tools"]))
    }

    /// Switches tools of the assistant off and on and starts the assistant again, which takes its tools when it
    /// starts. Also when the second command fails: what the first one saved is what a running assistant must have.
    pub fn switch_tools(&self, disable: &[String], enable: &[String]) -> Result<AssistantTools, Error> {
        let runner = self.runner();
        let run = || -> Result<AssistantTools, Error> {
            let mut list = None;
            for (command, names) in [("disable", disable), ("enable", enable)] {
                if !names.is_empty() {
                    let mut arguments = words(["assistant", command]);
                    arguments.extend(names.iter().cloned());
                    list = Some(runner.json(arguments)?);
                }
            }
            match list {
                Some(list) => Ok(list),
                None => runner.json(words(["assistant", "tools"])),
            }
        };
        let result = run();
        if let Some(desk) = self.desk() {
            desk.assistant().settings_changed();
        }
        result
    }

    // References.

    pub fn add_reference(&self, target: &TreeItem, note: &str) -> bool {
        let Some(id) = self.selected() else { return false };
        self.change(|runner| {
            let mut arguments = words(["ref", "add", &at(&id), &at(&target.id)]);
            if !note.is_empty() {
                arguments.extend(words(["--note", note]));
            }
            runner.call(arguments).map(drop)
        })
    }

    pub fn remove_reference(&self, target: &str) -> bool {
        let Some(id) = self.selected() else { return false };
        self.change(|runner| runner.call(words(["ref", "remove", &at(&id), &at(target)])).map(drop))
    }

    // Meetings.

    pub fn available_meetings(&self) -> Result<Vec<AvailableMeeting>, Error> {
        self.runner().json(words(["meeting", "available"]))
    }

    /// Reads the linked meetings of the selected node again, and nothing else: what was written into a
    /// recording's folder since (minutes, a transcript) then shows in its row.
    pub fn reload_meetings(&self) {
        let (id, deep) = {
            let view = self.state();
            (view.selection.clone(), view.include_subnodes)
        };
        let Some(id) = id else { return };
        let mut arguments = words(["meeting", "list", &at(&id)]);
        if deep {
            arguments.push("--recursive".to_string());
        }
        if let Some(fresh) = self.ask::<Vec<LinkedMeeting>>(arguments) {
            let changed = {
                let mut view = self.state();
                // The answer of a node the user has left since is not shown.
                let changed = view.selection.as_deref() == Some(id.as_str()) && fresh != view.meetings;
                if changed {
                    view.meetings = fresh;
                }
                changed
            };
            if changed {
                self.notify();
            }
        }
    }

    /// Links the recordings the user chose to the selected node, one after the other, each moved into the node's
    /// folder when `move_in` is asked and no node holds it yet. It stops at the first that fails; those before it
    /// stay linked.
    pub fn link_meetings(&self, meetings: &[AvailableMeeting], note: &str, move_in: bool) -> bool {
        let Some(id) = self.selected() else { return false };
        if meetings.is_empty() {
            return false;
        }
        self.change(|runner| {
            for meeting in meetings {
                let mut arguments = words(["meeting", "link", &at(&id), &meeting.folder]);
                if !note.is_empty() {
                    arguments.extend(words(["--note", note]));
                }
                if move_in && meeting.held_by.is_none() {
                    arguments.push("--move".to_string());
                }
                runner.call(arguments)?;
            }
            Ok(())
        })
    }

    pub fn unlink(&self, meeting: &LinkedMeeting) -> bool {
        self.change(|runner| runner.call(words(["meeting", "unlink", &meeting.node, &meeting.folder])).map(drop))
    }

    /// Opens a linked recording in the recorder's own application.
    pub fn open_in_studio(&self, meeting: &LinkedMeeting) -> bool {
        self.tell(words(["meeting", "open", &meeting.node, meeting.path.as_deref().unwrap_or(&meeting.folder)]))
    }

    /// Moves a linked recording's folder into its node's folder, or back into the meetings folder.
    pub fn move_recording(&self, meeting: &LinkedMeeting, back: bool) -> bool {
        self.change(|runner| {
            let mut arguments = words(["meeting", "move", &meeting.node, meeting.path.as_deref().unwrap_or(&meeting.folder)]);
            if back {
                arguments.push("--back".to_string());
            }
            runner.call(arguments).map(drop)
        })
    }

    // Emails.

    /// The newest emails that match, leaving out those already saved in `target` or under it.
    pub fn search_mailbox(&self, text: &str, not_in: &TreeItem) -> Result<Vec<MailboxMessage>, Error> {
        self.runner().json(words(["email", "search", text, "--top", &MAILBOX_SEARCH_SIZE.to_string(), "--not-in", &at(&not_in.id)]))
    }

    pub fn peek_mailbox(&self, id: &str) -> Result<MailboxPeek, Error> {
        self.runner().json(words(["email", "peek", id]))
    }

    /// `progress` is told how many of the ids are done, before each one and at the end.
    pub fn add_emails(&self, ids: &[String], target: &TreeItem, thread: bool, attachments: bool, note: &str, progress: &dyn Fn(usize)) -> bool {
        self.change(|runner| {
            for (done, message) in ids.iter().enumerate() {
                progress(done);
                let mut arguments = words(["email", "add", &at(&target.id), message]);
                if thread {
                    arguments.push("--thread".to_string());
                }
                if !attachments {
                    arguments.push("--no-attachments".to_string());
                }
                if !note.is_empty() {
                    arguments.extend(words(["--note", note]));
                }
                runner.call(arguments)?;
            }
            progress(ids.len());
            Ok(())
        })
    }

    /// The disclaimers in the emails' saved text, in the order of `emails`.
    pub fn find_disclaimers(&self, emails: &[SavedEmail]) -> Result<Vec<EmailDisclaimers>, Error> {
        let runner = self.runner();
        let mut found: Vec<(String, EmailDisclaimers)> = Vec::new();
        // The emails can be of several nodes (with the nodes under the selected one shown).
        for (node, group) in by_node(emails, |email| &email.node) {
            let mut arguments = words(["email", "disclaimers", &node]);
            arguments.extend(group.iter().map(|email| email.key.clone()));
            for item in runner.json::<Vec<EmailDisclaimers>>(arguments)? {
                found.push((format!("{node}|{}", item.key), item));
            }
        }
        Ok(emails.iter().filter_map(|email| found.iter().find(|(id, _)| *id == email.id()).map(|(_, item)| item.clone())).collect())
    }

    /// Removes the chosen parts; a cut holds the email, the hash its parts were found with and their ids. One call
    /// per node, which checks every email before it changes any.
    pub fn remove_disclaimers(&self, cuts: &[(SavedEmail, String, Vec<String>)]) -> bool {
        let wanted: Vec<&(SavedEmail, String, Vec<String>)> = cuts.iter().filter(|cut| !cut.2.is_empty()).collect();
        self.change(|runner| {
            let mut nodes: Vec<&str> = wanted.iter().map(|cut| cut.0.node.as_str()).collect();
            nodes.sort();
            nodes.dedup();
            for node in nodes {
                let plan: Vec<Value> = wanted.iter().filter(|cut| cut.0.node == node).map(|cut| json!({ "email": cut.0.key, "hash": cut.1, "lines": cut.2 })).collect();
                runner.with_input(words(["email", "clean", node, "--plan", "-"]), &Value::Array(plan).to_string())?;
            }
            Ok(())
        })
    }

    pub fn restore_text(&self, email: &SavedEmail) -> bool {
        self.change(|runner| runner.call(words(["email", "clean", &email.node, &email.key, "--restore"])).map(drop))
    }

    // The user's folders for emails and attachments.

    /// Adds a folder to the selected node; with emails or attachment files, files them in it.
    pub fn add_mail_folder(&self, name: &str, emails: &[SavedEmail], files: &[String]) -> bool {
        let node = self.selected_node();
        self.change(|runner| {
            runner.call(words(["email", "folder", "add", &node, name]))?;
            if !emails.is_empty() {
                let mut arguments = words(["email", "move", &node]);
                arguments.extend(emails.iter().map(|email| email.key.clone()));
                arguments.extend(words(["--to", name]));
                runner.call(arguments)?;
            }
            if !files.is_empty() {
                let mut arguments = words(["attachment", "move", &node]);
                arguments.extend(files.iter().cloned());
                arguments.extend(words(["--to", name]));
                runner.call(arguments)?;
            }
            Ok(())
        })
    }

    pub fn rename_mail_folder(&self, name: &str, new: &str) -> bool {
        let node = self.selected_node();
        let done = self.change(|runner| runner.call(words(["email", "folder", "rename", &node, name, new])).map(drop));
        // The folder stays open under its new name.
        if done && let Some(id) = self.selected() {
            let key = ViewMemory::<Arc<dyn Store>>::key("mailfolders.open", &id);
            let mut open = self.memory.set(&key);
            if open.remove(name) {
                open.insert(new.to_string());
                self.remember(self.memory.save_set(&open, &key));
            }
        }
        done
    }

    pub fn remove_mail_folder(&self, name: &str) -> bool {
        let node = self.selected_node();
        self.change(|runner| runner.call(words(["email", "folder", "remove", &node, name])).map(drop))
    }

    /// `folder` none: out of any folder. Only the selected node's own emails can be filed in its folders.
    pub fn move_emails(&self, emails: &[SavedEmail], folder: Option<&str>) -> bool {
        if emails.is_empty() {
            return false;
        }
        let node = self.selected_node();
        self.change(|runner| {
            let mut arguments = words(["email", "move", &node]);
            arguments.extend(emails.iter().map(|email| email.key.clone()));
            arguments.extend(folder.map_or_else(|| words(["--out"]), |folder| words(["--to", folder])));
            runner.call(arguments).map(drop)
        })
    }

    /// One command for the things of each node: `words… <node> <things…> <more…>`.
    fn each_node<T>(&self, items: &[T], node: impl Fn(&T) -> &str, thing: impl Fn(&T) -> String, command: &[&str], more: &[&str]) -> bool {
        self.change(|runner| {
            for (node, group) in by_node(items, &node) {
                let mut arguments = words(command);
                arguments.push(node);
                arguments.extend(group.into_iter().map(&thing));
                arguments.extend(words(more));
                runner.call(arguments)?;
            }
            Ok(())
        })
    }

    /// Hides saved emails from the list, or shows them again; each in its own node.
    pub fn hide_emails(&self, emails: &[SavedEmail], hidden: bool) -> bool {
        !emails.is_empty() && self.each_node(emails, |email| &email.node, |email| email.key.clone(), &["email", if hidden { "hide" } else { "unhide" }], &[])
    }

    fn attachment_rows(&self, files: &[String]) -> Vec<SavedAttachment> {
        self.state().attachments.iter().filter(|row| files.contains(&row.file)).cloned().collect()
    }

    /// Marks saved attachments (by file) as documents of their node, or takes the mark away. Only attachments the
    /// list holds: a file named from elsewhere (a page) is left alone.
    pub fn mark_attachments(&self, files: &[String], document: bool) -> bool {
        let rows = self.attachment_rows(files);
        !rows.is_empty() && self.each_node(&rows, |row| &row.node, |row| row.file.clone(), &["attachment", "mark"], &["--as", if document { "document" } else { "none" }])
    }

    /// Puts saved attachments (by file) in the History of their node, or takes them out. Nothing moves on disk.
    pub fn archive_attachments(&self, files: &[String], archived: bool) -> bool {
        let rows = self.attachment_rows(files);
        !rows.is_empty() && self.each_node(&rows, |row| &row.node, |row| row.file.clone(), &["attachment", if archived { "archive" } else { "unarchive" }], &[])
    }

    /// The user's answer to the review: these go to History, and those are current (not proposed again).
    pub fn settle_review(&self, archive: &[AttachmentProposal], keep: &[AttachmentProposal]) -> bool {
        self.change(|runner| {
            for (command, proposals) in [("archive", archive), ("keep", keep)] {
                for (node, group) in by_node(proposals, |proposal| &proposal.node) {
                    let mut arguments = words(["attachment", command, &node]);
                    arguments.extend(group.iter().map(|proposal| proposal.file.clone()));
                    runner.call(arguments)?;
                }
            }
            Ok(())
        })
    }

    pub fn move_attachments(&self, files: &[String], target: &AttachmentTarget) -> bool {
        if files.is_empty() {
            return false;
        }
        let node = self.selected_node();
        self.change(|runner| {
            let mut arguments = words(["attachment", "move", &node]);
            arguments.extend(files.iter().cloned());
            arguments.extend(match target {
                AttachmentTarget::Folder(name) => words(["--to", name]),
                AttachmentTarget::None => words(["--out"]),
                AttachmentTarget::WithEmail => words(["--with-email"]),
            });
            runner.call(arguments).map(drop)
        })
    }

    pub fn remove_email(&self, email: &SavedEmail) -> bool {
        self.change(|runner| runner.call(words(["email", "remove", &email.node, &email.key, "--confirm"])).map(drop))
    }

    // Documents.

    /// Takes the document mark from an attachment shown among the documents.
    pub fn unmark_document(&self, document: &SavedDocument) -> bool {
        self.change(|runner| runner.call(words(["attachment", "mark", &document.node, &document.file, "--as", "none"])).map(drop))
    }

    /// Makes an empty Word, Excel or PowerPoint document in the node. Its file, or none when the tool refused (the
    /// reason is shown).
    pub fn new_document(&self, node: &str, name: &str) -> Option<String> {
        let mut file = None;
        let made = self.change(|runner| {
            let answer = runner.call(words(["doc", "new", node, name]))?;
            file = answer.get("file").and_then(Value::as_str).map(str::to_string);
            Ok(())
        });
        if made { file } else { None }
    }

    /// Puts documents in the History of their node, or takes them out. Nothing moves on disk.
    pub fn archive_documents(&self, documents: &[SavedDocument], archived: bool) -> bool {
        !documents.is_empty() && self.each_node(documents, |document| &document.node, |document| document.file.clone(), &["doc", if archived { "archive" } else { "unarchive" }], &[])
    }

    /// Links documents of one node as versions, oldest first: each is the version after the one before it.
    pub fn link_versions(&self, documents: &[SavedDocument]) -> bool {
        let Some(first) = documents.first() else { return false };
        self.change(|runner| {
            let mut arguments = words(["doc", "version", "link", &first.node]);
            arguments.extend(documents.iter().map(|document| document.file.clone()));
            runner.call(arguments).map(drop)
        })
    }

    /// What changed in a document since the version before it in its line; the text of the parts named.
    pub fn version_changes(&self, document: &SavedDocument, pages: &[i64], removed: &[i64], pictures: bool, pair: Option<(i64, i64)>) -> Result<VersionChanges, Error> {
        let list = |numbers: &[i64]| numbers.iter().map(i64::to_string).collect::<Vec<_>>().join(",");
        let mut arguments = words(["doc", "version", "changes", &document.node, &document.file]);
        if !pages.is_empty() {
            arguments.extend(words(["--pages", &list(pages)]));
        }
        if !removed.is_empty() {
            arguments.extend(words(["--removed", &list(removed)]));
        }
        if pictures {
            arguments.push("--pictures".to_string());
        }
        if let Some((now, old)) = pair {
            arguments.extend(words(["--pair", &format!("{now}:{old}")]));
        }
        self.runner().json(arguments)
    }

    /// Takes documents out of their lines of versions; the rest of each line stays linked.
    pub fn unlink_versions(&self, documents: &[SavedDocument]) -> bool {
        self.each_node(documents, |document| &document.node, |document| document.file.clone(), &["doc", "version", "unlink"], &[])
    }

    pub fn add_document_folder(&self, node: &str, path: &str) -> bool {
        self.change(|runner| runner.call(words(["doc", "folder", "add", node, path])).map(drop))
    }

    pub fn rename_document_folder(&self, folder: &DocumentFolder, name: &str) -> bool {
        self.change(|runner| runner.call(words(["doc", "folder", "rename", &folder.node, &folder.path, name])).map(drop))
    }

    /// Removes a folder of documents: what is in it goes to the folder above it; nothing is deleted.
    pub fn remove_document_folder(&self, folder: &DocumentFolder) -> bool {
        self.change(|runner| runner.call(words(["doc", "folder", "remove", &folder.node, &folder.path])).map(drop))
    }

    /// Puts documents in a folder of their node's documents, or in none.
    pub fn move_documents(&self, documents: &[SavedDocument], folder: Option<&str>) -> bool {
        let more: Vec<&str> = folder.map_or_else(|| vec!["--out"], |folder| vec!["--to", folder]);
        self.each_node(documents, |document| &document.node, |document| document.file.clone(), &["doc", "move"], &more)
    }

    pub fn rename_document(&self, document: &SavedDocument, name: &str) -> bool {
        self.change(|runner| runner.call(words(["doc", "rename", &document.node, &document.name, name])).map(drop))
    }

    /// A new email with these documents (full paths) attached, opened in the mail application to finish and send.
    pub fn mail_documents(&self, files: &[String], recipients: &[String], subject: &str) -> bool {
        let Some(node) = self.state().detail.as_ref().map(|detail| detail.path.clone()) else { return false };
        self.change(|runner| {
            let mut arguments = words(["doc", "mail", &node]);
            arguments.extend(files.iter().cloned());
            for recipient in recipients {
                arguments.extend(words(["--recipient", recipient]));
            }
            if !subject.is_empty() {
                arguments.extend(words(["--subject", subject]));
            }
            runner.call(arguments).map(drop)
        })
    }

    /// A PDF of an Office document, made through the tool, to show it page by page: the PDF and what its pages are.
    pub fn render(&self, file: &str) -> Result<(String, String), Error> {
        let answer = self.runner().call(words(["file", "render", file]))?;
        let text = |key: &str| answer.get(key).and_then(Value::as_str).map(str::to_string).ok_or_else(|| Error::new("answer", format!("The answer of \"file render\" has no {key}.")));
        Ok((text("pdf")?, text("unit")?))
    }

    // The trash dialog.

    /// Asks before documents, attachments or a saved email go to the trash.
    pub fn ask_trash(&self, request: TrashRequest) {
        self.set(|view| view.pending_trash = Some(request));
    }

    /// Does what the user said yes to in the trash dialog.
    pub fn trash(&self, request: &TrashRequest) -> bool {
        self.set(|view| view.pending_trash = None);
        match request {
            // The lists can hold things of the nodes inside the selected one: each goes from its own node.
            TrashRequest::Documents(documents) => self.each_node(documents, |document| &document.node, |document| document.name.clone(), &["doc", "remove"], &["--confirm"]),
            TrashRequest::Attachments(files) => self.each_node(files, |file| &file.node, |file| file.file.clone(), &["attachment", "remove"], &["--confirm"]),
            TrashRequest::Email(email) => self.remove_email(email),
        }
    }

    // Search.

    pub fn run_search(&self) {
        let (text, transcripts) = {
            let view = self.state();
            (crate::assistant::talks::trimmed_spaces(&view.search_text).to_string(), view.search_transcripts)
        };
        if text.is_empty() {
            self.set(|view| view.hits = None);
            return;
        }
        self.set(|view| view.working += 1);
        let mut arguments = words(["search", &text]);
        if transcripts {
            arguments.push("--transcripts".to_string());
        }
        let hits = self.ask::<Vec<SearchHit>>(arguments);
        self.set(|view| {
            if hits.is_some() {
                view.hits = hits;
            }
            view.working -= 1;
        });
    }

    pub fn set_search(&self, text: &str, transcripts: bool) {
        self.set(|view| {
            view.search_text = text.to_string();
            view.search_transcripts = transcripts;
        });
    }

    /// A hit of the search: its node is shown, on the tab the hit is in.
    pub fn open_hit(&self, hit: &SearchHit) {
        self.set(|view| {
            view.hits = None;
            view.search_text.clear();
        });
        self.reveal(&hit.node_id);
        if let Some(tab) = DetailTab::of_hit(&hit.r#type) {
            self.set(|view| view.tab = tab);
        }
    }

    // What one list asks another to show.

    pub fn set_tab(&self, tab: DetailTab) {
        self.set(|view| view.tab = tab);
    }

    pub fn set_include_subnodes(&self, deep: bool) {
        self.set(|view| view.include_subnodes = deep);
        self.load_selection();
    }

    pub fn set_sheet(&self, sheet: Option<ActiveSheet>) {
        self.set(|view| view.sheet = sheet);
    }

    pub fn ask_removal(&self, item: Option<TreeItem>) {
        self.set(|view| view.pending_removal = item);
    }

    pub fn dismiss_error(&self) {
        self.set(|view| view.error_message = None);
    }

    /// Lets go of a pending yes (a synced folder, the trash): the user said no.
    pub fn cancel_pending(&self) {
        self.set(|view| {
            view.pending_root = None;
            view.pending_top = None;
            view.pending_trash = None;
            view.pending_removal = None;
        });
    }

    /// The Emails tab took what it was asked to show (and the other lists theirs).
    pub fn shown_asked(&self) {
        self.set(|view| {
            view.email_to_show = None;
            view.file_to_show = None;
            view.attachment_to_show = None;
            view.version_to_show = None;
        });
    }

    /// A file of the node among the files (the folders above it opened).
    pub fn show_in_files(&self, file: &str) {
        self.set(|view| {
            view.file_to_show = Some(file.to_string());
            view.tab = DetailTab::Files;
        });
    }

    /// Another email over the narrative's page (a message of the same conversation).
    pub fn show_story_email(&self, id: &str) {
        self.set(|view| view.story_email = Some(id.to_string()));
    }

    pub fn close_story_email(&self) {
        self.set(|view| view.story_email = None);
    }

    /// Shows an email in the Emails tab: its folder and conversation open and its row selected.
    pub fn reveal_email(&self, id: &str) {
        // A hidden email is not in the list unless hidden ones are shown: the story may still name it.
        let hidden = self.state().emails.iter().any(|email| email.id() == id && email.is_hidden());
        if hidden {
            self.set_show_hidden(true);
        }
        self.set(|view| {
            view.email_to_show = Some(id.to_string());
            view.tab = DetailTab::Emails;
        });
    }

    /// From an attachment to the email it came with: the Emails tab, that email selected.
    pub fn show_email_of(&self, attachment: &SavedAttachment) {
        self.set(|view| {
            view.email_to_show = Some(format!("{}|{}", attachment.node, attachment.email.key));
            view.tab = DetailTab::Emails;
        });
    }

    /// Goes to what a document is: a file of a node's folder in Files, an attachment in Attachments. A document of
    /// a node inside the selected one is shown in its own node.
    pub fn show_source(&self, document: &SavedDocument) {
        if !document.is_own_file() && !document.is_attachment() {
            return;
        }
        let own = document.is_own_file();
        let elsewhere = self.set(|view| {
            if own {
                view.file_to_show = Some(document.file.clone());
            } else {
                view.attachment_to_show = Some(document.file.clone());
            }
            (view.detail.as_ref().map(|detail| detail.path.as_str()) != Some(document.node.as_str())).then(|| explorer::node_id(&view.roots, &document.node)).flatten()
        });
        if let Some(id) = elsewhere {
            self.reveal(&id);
        }
        self.set(|view| view.tab = if own { DetailTab::Files } else { DetailTab::Attachments });
    }

    // The assistant in this window.

    pub fn owns_assistant(&self) -> bool {
        self.desk().is_some_and(|desk| desk.assistant_owner().as_deref() == Some(self.id.as_str()))
    }

    /// The toolbar button and the menu: hidden ↔ panel. With the assistant in its own window, back to the panel.
    pub fn toggle_assistant(&self) {
        let placement = self.set(|view| {
            view.assistant_placement = if view.assistant_placement == AssistantPlacement::Panel { AssistantPlacement::Hidden } else { AssistantPlacement::Panel };
            view.assistant_placement
        });
        self.placed(placement);
    }

    pub fn set_assistant_placement(&self, placement: AssistantPlacement) {
        self.set(|view| view.assistant_placement = placement);
        self.placed(placement);
    }

    fn placed(&self, placement: AssistantPlacement) {
        let Some(desk) = self.desk() else { return };
        if placement == AssistantPlacement::Hidden {
            desk.assistant_hidden(&self.id);
        } else {
            desk.give_assistant(&self.id);
        }
    }

    /// The window the assistant went to hides it here; nothing else follows from it.
    pub(crate) fn assistant_taken(&self) {
        self.set(|view| view.assistant_placement = AssistantPlacement::Hidden);
    }

    /// The document the user has open in Documents or Files, and where in it; the assistant is told of every change.
    pub fn set_viewing(&self, viewing: Option<DocumentView>) {
        let changed = self.set(|view| {
            let changed = view.viewing != viewing;
            view.viewing = viewing.clone();
            changed
        });
        if changed && self.owns_assistant() && let Some(desk) = self.desk() {
            desk.assistant().set_view(viewing.map(|viewing| Value::Object(viewing.json())));
        }
    }

    /// The email or conversation selected in Emails; the assistant is told of every change.
    pub fn set_mail_selection(&self, selection: Option<MailSelection>) {
        let changed = self.set(|view| {
            let changed = view.mail_selection != selection;
            view.mail_selection = selection.clone();
            changed
        });
        if changed && self.owns_assistant() && let Some(desk) = self.desk() {
            desk.assistant().set_mail_selection(selection.map(|selection| Value::Object(selection.json())));
        }
    }

    // What the application opens.

    pub fn open_file(&self, path: Option<&str>) -> Option<Open> {
        path.map(|path| Open::File(path.to_string()))
    }

    pub fn show_in_finder(&self, path: Option<&str>) -> Option<Open> {
        path.map(|path| Open::Finder(path.to_string()))
    }

    /// A link of an email or a document. What is read is not trusted: only an address of the web or of mail is
    /// given to the system; anything else (a script, a file, another application's scheme) is refused and said.
    pub fn open_link(&self, text: Option<&str>) -> Option<Open> {
        let text = text?;
        if places::openable_link(text) {
            return Some(Open::Link(text.to_string()));
        }
        self.set(|view| view.error_message = Some("This link is not an address of the web or of mail, and was not opened.".to_string()));
        None
    }

    /// Opens Claude Code in the node's folder, through the tool.
    pub fn open_claude(&self, item: &TreeItem) -> bool {
        self.tell(words(["node", "claude", &at(&item.id)]))
    }

    /// A folder to open in cmux, by the cmux command of the tool's settings. Without that setting nothing opens
    /// and the message names it: the application knows no place of its own for the program.
    pub fn open_in_cmux(&self, folder: Option<&str>) -> Option<Open> {
        let folder = folder?;
        let key = format!("{}CMUX_COMMAND", worktrail_core::brand::ENV_PREFIX);
        let shown = match self.runner().call(words(["config", "show"])) {
            Ok(shown) => shown,
            Err(error) => {
                self.fail(&error);
                return None;
            }
        };
        let command = shown.get("settings").and_then(Value::as_array).into_iter().flatten().find(|setting| setting.get("key").and_then(Value::as_str) == Some(key.as_str())).and_then(|setting| setting.get("value").and_then(Value::as_str)).filter(|value| !value.is_empty()).map(str::to_string);
        match command {
            Some(command) => Some(Open::Program { command, arguments: vec![folder.to_string()] }),
            None => {
                self.say(&format!("{key} is not set: the cmux command, e.g. /Applications/cmux.app/Contents/Resources/bin/cmux. Set it in Settings."));
                None
            }
        }
    }

    /// Something the application itself has to tell the user (a program that could not be started).
    pub fn say(&self, message: &str) {
        self.set(|view| view.error_message = Some(message.to_string()));
    }
}

/// Where attachments are moved: a folder of the user's, out of any, or with their email.
#[derive(Debug, Clone, PartialEq)]
pub enum AttachmentTarget {
    Folder(String),
    None,
    WithEmail,
}

fn adopt_arguments(chosen: &[(String, NodeKind)]) -> Vec<String> {
    let mut arguments = words(["adopt"]);
    for (path, kind) in chosen {
        arguments.extend(words(["--node", &format!("{path}={}", kind.id())]));
    }
    arguments
}

/// The keys the narrative's page keeps the reader's language and its list of chapters under.
pub const STORY_LANGUAGE_KEY: &str = "view.story.language";
pub const STORY_NAV_KEY: &str = "view.story.nav";
