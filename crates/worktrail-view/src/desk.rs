//! Port of app/Sources/worktree-app/Desk.swift: what is one for the whole application, whatever the number of its
//! windows: the windows' models by window id, the assistant, "Show Hidden" and the flags the application was
//! started with.
//!
//! Every main window has a `Workspace` of its own (its selected node, its section, its sheets), so several nodes
//! can be open side by side. The assistant is one: two agent programs on its one database of conversations fail,
//! so it belongs to one window at a time, the one it was last shown in. There is no way here to start a second.

use crate::assistant::talks::{Heard, Talks};
use crate::commands::Commands;
use crate::memory::{Store, ViewMemory};
use crate::places;
use crate::workspace::Workspace;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, Weak};

const SHOW_HIDDEN_KEY: &str = "view.showHidden";

#[derive(Default)]
struct Windows {
    /// The models of the main windows, by window id. A closed window's model is dropped, but the last one's stays
    /// (`parked`), so that the window opened again is as it was left.
    models: BTreeMap<String, Arc<Workspace>>,
    /// The main windows on screen.
    open: BTreeSet<String>,
    /// The window closed last when no other was left: the next new window is that one again.
    parked: Option<String>,
    /// Windows closed for good: a late request for their model must not put one back.
    gone: BTreeSet<String>,
    /// The node a window that is about to open starts on ("Open in New Window").
    starting: BTreeMap<String, String>,
    /// Windows asked for from outside a view (the assistant's `open_windows`): a main window opens them.
    wanted: Vec<String>,
    /// The window the assistant is shown in and follows; none while it is hidden everywhere.
    assistant_owner: Option<String>,
    /// The launch flags passed on to every command.
    arguments: Vec<String>,
    show_hidden: bool,
    next: u64,
}

pub struct Desk {
    commands: Arc<dyn Commands>,
    store: Arc<dyn Store>,
    assistant: Arc<Talks>,
    /// The Settings window's own model: no window's, because Settings is the key window while it is used.
    settings: Arc<Workspace>,
    windows: Mutex<Windows>,
    /// Goes up when a prompt was added, changed, removed or switched: the assistant's panel reads them again.
    prompts_edition: AtomicU64,
    /// New ids for windows; the application may give its own to `model`.
    this: Weak<Desk>,
}

struct Ears(Weak<Desk>);

impl Heard for Ears {
    fn tree_changed(&self) {
        if let Some(desk) = self.0.upgrade() {
            desk.changed(None);
        }
    }

    fn window(&self, node: &str) {
        if let Some(desk) = self.0.upgrade() {
            desk.want(node);
        }
    }

    fn transferred(&self, to: Option<&str>) {
        let Some(desk) = self.0.upgrade() else { return };
        let owner = {
            let windows = desk.windows();
            windows.assistant_owner.as_ref().and_then(|owner| windows.models.get(owner).cloned())
        };
        if let Some(model) = owner {
            model.assistant_moved(to);
        }
    }

    fn history(&self, entries: &[String]) {
        if let Some(desk) = self.0.upgrade() {
            // Kept for the next start; a failure to keep it loses only that.
            let _ = desk.store.put(crate::assistant::talks::HISTORY_KEY, crate::memory::StoredValue::List(entries.to_vec()));
        }
    }
}

impl Desk {
    /// `arguments`: what the application was started with (`places::launch_arguments` keeps what is passed on).
    /// `store`: the application's preferences, wherever it keeps them. `assistant`: the one assistant.
    pub fn new(commands: Arc<dyn Commands>, store: Arc<dyn Store>, assistant: Arc<Talks>, arguments: &[String]) -> Arc<Desk> {
        let show_hidden = ViewMemory::new(store.clone()).flag(SHOW_HIDDEN_KEY);
        let desk = Arc::new_cyclic(|this: &Weak<Desk>| Desk {
            settings: Arc::new(Workspace::new("settings", commands.clone(), this.clone(), store.clone(), None)),
            commands,
            store,
            assistant,
            windows: Mutex::new(Windows { arguments: places::launch_arguments(arguments), show_hidden, ..Windows::default() }),
            prompts_edition: AtomicU64::new(0),
            this: this.clone(),
        });
        desk.assistant.listen(Arc::new(Ears(Arc::downgrade(&desk))));
        desk
    }

    fn windows(&self) -> MutexGuard<'_, Windows> {
        self.windows.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    pub fn assistant(&self) -> &Arc<Talks> {
        &self.assistant
    }

    pub fn settings(&self) -> &Arc<Workspace> {
        &self.settings
    }

    pub fn arguments(&self) -> Vec<String> {
        self.windows().arguments.clone()
    }

    /// The flags the application was started with, which override what Settings saves.
    pub fn launch_overrides(&self) -> Vec<String> {
        self.windows().arguments.iter().step_by(2).cloned().collect()
    }

    pub fn show_hidden(&self) -> bool {
        self.windows().show_hidden
    }

    /// One for the application, so every window shows or leaves out the same; kept in the preferences.
    pub fn set_show_hidden(&self, shown: bool) {
        {
            let mut windows = self.windows();
            if windows.show_hidden == shown {
                return;
            }
            windows.show_hidden = shown;
        }
        let _ = ViewMemory::new(self.store.clone()).save_flag(shown, SHOW_HIDDEN_KEY);
    }

    pub fn prompts_edition(&self) -> u64 {
        self.prompts_edition.load(Ordering::SeqCst)
    }

    pub fn prompts_edited(&self) {
        self.prompts_edition.fetch_add(1, Ordering::SeqCst);
    }

    // Windows.

    fn fresh(windows: &mut Windows) -> String {
        windows.next += 1;
        format!("window-{}", windows.next)
    }

    /// The id of the next new main window: the parked one when there is one.
    pub fn next_window(&self) -> String {
        let mut windows = self.windows();
        if let Some(parked) = windows.parked.clone()
            && !windows.open.contains(&parked)
        {
            windows.parked = None;
            return parked;
        }
        Self::fresh(&mut windows)
    }

    /// The id of a new main window that starts on a node.
    pub fn window_on(&self, node: &str) -> String {
        let mut windows = self.windows();
        let id = Self::fresh(&mut windows);
        windows.starting.insert(id.clone(), node.to_string());
        id
    }

    /// Asks for a new main window on a node.
    pub fn want(&self, node: &str) {
        let id = self.window_on(node);
        self.windows().wanted.push(id);
    }

    /// The windows asked for, each given once: the first main window that takes them opens them.
    pub fn take_wanted(&self) -> Vec<String> {
        std::mem::take(&mut self.windows().wanted)
    }

    /// The model of a main window, made when the window is.
    pub fn model(&self, id: &str) -> Arc<Workspace> {
        let mut windows = self.windows();
        if let Some(model) = windows.models.get(id) {
            return model.clone();
        }
        let start_on = windows.starting.remove(id);
        let model = Arc::new(Workspace::new(id, self.commands.clone(), self.this.clone(), self.store.clone(), start_on));
        // A window that was closed for good gets a model nobody else knows, which goes with its view.
        if !windows.gone.contains(id) {
            windows.models.insert(id.to_string(), model.clone());
        }
        model
    }

    /// The model of a main window that exists: for the windows that belong to it (the assistant's, Add Emails).
    pub fn existing(&self, id: &str) -> Option<Arc<Workspace>> {
        self.windows().models.get(id).cloned()
    }

    pub fn open(&self) -> BTreeSet<String> {
        self.windows().open.clone()
    }

    pub fn appeared(&self, id: &str) {
        let mut windows = self.windows();
        windows.open.insert(id.to_string());
        if windows.parked.as_deref() == Some(id) {
            windows.parked = None;
        }
    }

    /// A main window was closed. The last one's model is kept for the window that is opened next.
    pub fn closed(&self, id: &str) {
        let mut windows = self.windows();
        if !windows.open.remove(id) {
            return;
        }
        if windows.open.is_empty() {
            windows.parked = Some(id.to_string());
            return;
        }
        if windows.assistant_owner.as_deref() == Some(id) {
            windows.assistant_owner = None;
        }
        windows.models.remove(id);
        windows.gone.insert(id.to_string());
    }

    // The assistant.

    pub fn assistant_owner(&self) -> Option<String> {
        self.windows().assistant_owner.clone()
    }

    /// The assistant goes to this window: the window it was in hides it.
    pub fn give_assistant(&self, id: &str) {
        let (before, model) = {
            let mut windows = self.windows();
            let before = windows.assistant_owner.clone().filter(|owner| owner != id).and_then(|owner| windows.models.get(&owner).cloned());
            windows.assistant_owner = Some(id.to_string());
            (before, windows.models.get(id).cloned())
        };
        if let Some(before) = before {
            before.assistant_taken();
        }
        self.assistant.start();
        if let Some(model) = model {
            self.assistant.set_focus(model.selected_item().as_ref());
            let view = model.view();
            self.assistant.set_view(view.viewing.map(|viewing| serde_json::Value::Object(viewing.json())));
            self.assistant.send_view();
            self.assistant.set_mail_selection(view.mail_selection.map(|selection| serde_json::Value::Object(selection.json())));
        }
    }

    /// The window hid the assistant; the program stays, as before, for when it is shown again.
    pub fn assistant_hidden(&self, id: &str) {
        let mut windows = self.windows();
        if windows.assistant_owner.as_deref() == Some(id) {
            windows.assistant_owner = None;
        }
    }

    // What one window does that the others must know.

    fn others(&self) -> Vec<Arc<Workspace>> {
        let windows = self.windows();
        windows.open.iter().filter_map(|id| windows.models.get(id).cloned()).collect()
    }

    /// The tree or a node was changed (by a window, or with none by the assistant): the other windows read again.
    pub fn changed(&self, source: Option<&str>) {
        for model in self.others() {
            if Some(model.id.as_str()) != source {
                model.refresh_soon();
            }
        }
    }

    /// The tree's folder was changed in one window: a `--root` the application was started with no longer holds,
    /// and every window shows the new tree.
    pub fn root_changed(&self, path: &str) {
        let models: Vec<Arc<Workspace>> = {
            let mut windows = self.windows();
            windows.arguments = places::without_root(&windows.arguments);
            windows.models.values().cloned().collect()
        };
        let was_running = self.assistant.is_started();
        self.assistant.shut_down();
        for model in models {
            model.show_root(path);
        }
        if was_running {
            self.assistant.start();
        }
    }

    /// Settings were saved: every window reads everything again with them, and the assistant starts over.
    pub fn settings_changed(&self) {
        let mut models: Vec<Arc<Workspace>> = self.windows().models.values().cloned().collect();
        models.push(self.settings.clone());
        for model in models {
            model.start();
        }
        self.assistant.settings_changed();
    }
}
