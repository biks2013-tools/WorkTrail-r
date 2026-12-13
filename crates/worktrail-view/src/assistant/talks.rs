//! Port of app/Sources/worktree-app/AssistantModel.swift: the assistant as the app sees it. One conversation per
//! node (or of the whole tree), kept by the agent's program; answers of several nodes are written at the same time
//! and the panel shows the conversation of the node on screen.
//!
//! Nothing here starts a program. The application gives an `Agent` (what starts the agent, reads its settings and
//! reads documents for it) and hands every line the agent prints to `Talks::line`; a test gives a stand-in. Time
//! and new ids come from the `Clock` given, so a test decides them. What upstream delayed with timers (the view
//! told 0.4 s after it stops changing, the health looked at every 5 s) is asked of the application: `send_view`
//! and `tick` are plain calls.

use super::events::{AssistantEvent, AssistantLine, HistoryItem, PastConversation};
use super::health::TaskHealth;
use super::process::{AssistantRequest, ConfirmAnswer, Focus, Transport};
use super::settings::{AssistantCatalog, AssistantChoice, ModelTest};
use crate::activity::{ActivityEntry, ActivityKind, Fresh};
use crate::models::TreeItem;
use crate::prompt_history::PromptHistory;
use jiff::Timestamp;
use serde_json::Value;
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, MutexGuard};

/// What the conversations need from outside: the agent's program and its settings.
pub trait Agent: Send + Sync {
    /// The model chosen in the settings (none: not chosen yet); an error when the assistant cannot be set up.
    fn choice(&self) -> Result<Option<AssistantChoice>, String>;
    /// Starts the agent's program. Its lines are to be given to `Talks::line` with this `generation`, and its end
    /// to `Talks::exited`.
    fn start(&self, generation: u64) -> Result<Arc<dyn Transport>, String>;
    /// The providers and what each needs (the agent's `catalog`).
    fn catalog(&self) -> Result<AssistantCatalog, String>;
    /// Asks a model for one word, with the settings as saved.
    fn test(&self, provider: &str, model: &str) -> ModelTest;
    /// Keeps the chosen model in the settings.
    fn store(&self, choice: &AssistantChoice) -> Result<(), String>;
    /// The text of a document the agent cannot read itself (a PDF, rich text).
    fn extract(&self, path: &str) -> Result<String, String>;
}

/// The time now and what is new each time it is asked.
pub trait Clock: Send + Sync {
    fn now(&self) -> Timestamp;
    /// A new id for a question (a UUID upstream).
    fn id(&self) -> String;
}

/// What the conversations tell the rest of the application.
pub trait Heard: Send + Sync {
    /// Something to draw changed.
    fn changed(&self) {}
    /// The assistant changed the tree or a node: the windows read again.
    fn tree_changed(&self) {}
    /// The assistant asked for a new main window on a node (its id).
    fn window(&self, _node: &str) {}
    /// The conversation on screen was moved to another node (none: the whole tree): the app selects it.
    fn transferred(&self, _to: Option<&str>) {}
    /// The prompts sent changed: the application keeps them in its preferences.
    fn history(&self, _entries: &[String]) {}
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    User,
    Assistant,
    Notice,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ChatMessage {
    pub id: u64,
    pub role: Role,
    pub text: String,
    /// When it was asked or answered.
    pub at: Option<Timestamp>,
    /// For a question: the node's status then ("" for none).
    pub status: Option<String>,
}

/// One of the buttons of a confirmation. Every confirmation answers to the keyboard: one button takes Return and
/// one takes Escape.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Button {
    pub title: &'static str,
    pub answer: ConfirmAnswer,
    pub key: Option<Key>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Key {
    Return,
    Escape,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PendingConfirmation {
    pub id: String,
    pub summary: String,
    /// Asked every time, and its answer allows nothing else: sending an email.
    pub once: bool,
    /// Going out to the web: "allow all" means the web for the rest of the conversation, and no change.
    pub web: bool,
}

impl PendingConfirmation {
    pub fn title(&self) -> &'static str {
        if self.once {
            "The assistant wants to send an email"
        } else if self.web {
            "The assistant wants to go out to the web"
        } else {
            "The assistant wants to make a change"
        }
    }

    /// The buttons, in the order they stand. Sending is asked for each email: there is no "Allow All" for it. The
    /// web's wider answer covers the web for this conversation only, and is worded so.
    pub fn buttons(&self) -> Vec<Button> {
        let mut out = vec![Button { title: "Deny", answer: ConfirmAnswer::Deny, key: Some(Key::Escape) }];
        if self.once {
            // Nothing between the two.
        } else if self.web {
            out.push(Button { title: "Allow for This Conversation", answer: ConfirmAnswer::AllowAll, key: None });
        } else {
            out.push(Button { title: "Allow All", answer: ConfirmAnswer::AllowAll, key: None });
        }
        out.push(Button { title: if self.once { "Send" } else { "Allow" }, answer: ConfirmAnswer::Allow, key: Some(Key::Return) });
        out
    }

    /// Whether this answer is one the confirmation offers: a page or a key must not answer "allow all" to a send.
    pub fn offers(&self, answer: ConfirmAnswer) -> bool {
        self.buttons().iter().any(|button| button.answer == answer)
    }
}

/// The conversation of one node (or of the whole tree) as the app holds it. Several are held at the same time:
/// the one on screen, and every other whose answer is still being written.
#[derive(Debug, Clone, PartialEq)]
pub struct Talk {
    /// `tree` or `node:<id>`.
    pub key: String,
    /// The node it is about (none: the whole tree), as the tree last gave it.
    pub focus: Option<TreeItem>,
    /// The node's path when the tree's item is not known (a task that went on after a restart).
    pub path: Option<String>,
    pub messages: Vec<ChatMessage>,
    /// The answer being written.
    pub streaming: String,
    /// What the assistant is doing now ("Reading an email…").
    pub activity: String,
    pub running: bool,
    pub confirmation: Option<PendingConfirmation>,
    /// The earlier conversations of the node, newest first (the History menu).
    pub past: Vec<PastConversation>,
    /// When the answer in progress was asked for.
    pub started: Option<Timestamp>,
    /// The last time anything came from the answer in progress: text, a tool, a command, progress.
    pub last_sign: Timestamp,
}

impl Talk {
    fn new(key: &str, focus: Option<TreeItem>, path: Option<String>, now: Timestamp) -> Talk {
        Talk { key: key.to_string(), focus, path, messages: Vec::new(), streaming: String::new(), activity: String::new(), running: false, confirmation: None, past: Vec::new(), started: None, last_sign: now }
    }

    pub fn node_id(&self) -> Option<&str> {
        self.key.strip_prefix("node:")
    }

    pub fn title(&self) -> String {
        if let Some(focus) = &self.focus {
            return focus.title.clone();
        }
        if let Some(path) = &self.path {
            return path.rsplit('/').find(|part| !part.is_empty()).unwrap_or("").to_string();
        }
        if self.node_id().is_none() { "The whole tree" } else { "A node" }.to_string()
    }

    pub fn place(&self) -> String {
        if let Some(focus) = &self.focus {
            return focus.path.clone();
        }
        if let Some(path) = &self.path {
            return path.clone();
        }
        if self.node_id().is_none() { "No node is open" } else { "" }.to_string()
    }

    /// What was asked: the last question.
    pub fn question(&self) -> &str {
        self.messages.iter().rev().find(|message| message.role == Role::User).map_or("", |message| message.text.as_str())
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Status {
    Stopped,
    Starting,
    Ready,
    /// No model is chosen yet: the panel shows the model menu.
    NeedsModel,
    Failed(String),
}

/// What the panel draws.
#[derive(Debug, Clone, PartialEq)]
pub struct Snapshot {
    pub status: Status,
    /// The conversation on screen.
    pub talk: Talk,
    /// The tasks in progress, the longest-running first.
    pub tasks: Vec<Talk>,
    pub choice: Option<AssistantChoice>,
    pub catalog: Option<AssistantCatalog>,
    pub catalog_problem: Option<String>,
    pub draft: String,
    pub is_started: bool,
}

struct State {
    status: Status,
    talks: BTreeMap<String, Talk>,
    shown_key: String,
    now: Timestamp,
    choice: Option<AssistantChoice>,
    catalog: Option<AssistantCatalog>,
    catalog_problem: Option<String>,
    catalog_request: u64,
    draft: String,
    history: PromptHistory,
    activity_log: Vec<ActivityEntry>,
    transport: Option<Arc<dyn Transport>>,
    generation: u64,
    /// The node the user has selected; opened as soon as the assistant is free.
    wanted: Option<TreeItem>,
    opened_key: Option<String>,
    view: Option<Value>,
    /// What was last sent: none when nothing was, `Some(None)` when "nothing is open" was.
    view_sent: Option<Option<Value>>,
    mail: Option<Value>,
    mail_sent: Option<Option<Value>>,
    next: u64,
}

enum Effect {
    Changed,
    TreeChanged,
    Window(String),
    Transferred(Option<String>),
    History(Vec<String>),
    Extract(String, String, Option<Arc<dyn Transport>>),
}

pub struct Talks {
    agent: Arc<dyn Agent>,
    clock: Arc<dyn Clock>,
    heard: Mutex<Option<Arc<dyn Heard>>>,
    state: Mutex<State>,
    /// Counts what was told: a panel that draws the assistant looks at it to know there is something new.
    edition: std::sync::atomic::AtomicU64,
}

/// At most this many steps are kept for the Activity tab; the oldest go.
pub const ACTIVITY_LIMIT: usize = 3000;
/// The key the prompts sent are kept under in the application's preferences.
pub const HISTORY_KEY: &str = "assistant.prompts";

/// Swift's `.whitespacesAndNewlines`, which also holds the zero-width space.
fn trimmed(text: &str) -> &str {
    text.trim_matches(|c: char| c.is_whitespace() || c == '\u{200B}')
}

/// Swift's `.whitespaces`: spaces and tabs of every kind and the zero-width space, not the ends of lines.
pub(crate) fn trimmed_spaces(text: &str) -> &str {
    text.trim_matches(|c: char| c == '\t' || c == '\u{200B}' || (c.is_whitespace() && !matches!(c, '\n' | '\r' | '\u{0B}' | '\u{0C}' | '\u{85}' | '\u{2028}' | '\u{2029}')))
}

fn key_of(item: Option<&TreeItem>) -> String {
    item.map_or_else(|| "tree".to_string(), |item| format!("node:{}", item.id))
}

fn send(transport: &Option<Arc<dyn Transport>>, request: AssistantRequest) {
    if let Some(transport) = transport {
        // A line that cannot be written means the program is ending: its exit says so.
        let _ = transport.send(&request.json().to_string());
    }
}

impl State {
    fn fresh(&mut self, now: Timestamp) -> Fresh {
        self.next += 1;
        Fresh { id: self.next, now }
    }

    fn message(&mut self, role: Role, text: impl Into<String>, at: Option<Timestamp>, status: Option<String>) -> ChatMessage {
        self.next += 1;
        ChatMessage { id: self.next, role, text: text.into(), at, status }
    }

    fn log(&mut self, entry: ActivityEntry) {
        self.activity_log.push(entry);
        if self.activity_log.len() > ACTIVITY_LIMIT {
            let over = self.activity_log.len() - ACTIVITY_LIMIT;
            self.activity_log.drain(..over);
        }
    }

    /// The answer in progress ended without the assistant saying so (it stopped, or was started again).
    fn cut(&mut self, key: &str, notice: Option<&str>) {
        let add = match (self.talks.get(key), notice) {
            (Some(talk), Some(notice)) if talk.running => Some(self.message(Role::Notice, notice, None, None)),
            _ => None,
        };
        if let Some(talk) = self.talks.get_mut(key) {
            talk.messages.extend(add);
            talk.running = false;
            talk.streaming.clear();
            talk.activity.clear();
            talk.confirmation = None;
            talk.started = None;
        }
    }

    fn cut_all(&mut self, notice: &str) {
        for key in self.talks.keys().cloned().collect::<Vec<_>>() {
            self.cut(&key, Some(notice));
        }
    }

    fn send_view(&mut self) {
        if self.status != Status::Ready || self.transport.is_none() || self.view_sent.as_ref() == Some(&self.view) {
            return;
        }
        self.view_sent = Some(self.view.clone());
        send(&self.transport, AssistantRequest::View { view: self.view.clone() });
    }

    fn send_mail(&mut self) {
        if self.status != Status::Ready || self.transport.is_none() || self.mail_sent.as_ref() == Some(&self.mail) {
            return;
        }
        self.mail_sent = Some(self.mail.clone());
        send(&self.transport, AssistantRequest::Selected { selected: self.mail.clone() });
    }

    fn open_wanted_if_free(&mut self) {
        let key = key_of(self.wanted.as_ref());
        if self.status != Status::Ready || self.transport.is_none() || self.opened_key.as_deref() == Some(key.as_str()) {
            return;
        }
        self.opened_key = Some(key);
        // The conversation shown now does not know what is on screen.
        self.view_sent = None;
        self.mail_sent = None;
        send(&self.transport, AssistantRequest::Open { focus: self.wanted.as_ref().map(|item| Focus { id: item.id.clone(), path: item.path.clone() }) });
        self.send_view();
        self.send_mail();
    }

    fn shown(&self) -> Talk {
        self.talks.get(&self.shown_key).cloned().unwrap_or_else(|| Talk::new(&self.shown_key, None, None, self.now))
    }
}

impl Talks {
    /// `history`: the prompts sent before, as the application kept them (`HISTORY_KEY`).
    pub fn new(agent: Arc<dyn Agent>, clock: Arc<dyn Clock>, history: Vec<String>) -> Talks {
        let now = clock.now();
        let mut talks = BTreeMap::new();
        talks.insert("tree".to_string(), Talk::new("tree", None, None, now));
        let state = State {
            status: Status::Stopped,
            talks,
            shown_key: "tree".to_string(),
            now,
            choice: None,
            catalog: None,
            catalog_problem: None,
            catalog_request: 0,
            draft: String::new(),
            history: PromptHistory::new(history, 200),
            activity_log: Vec::new(),
            transport: None,
            generation: 0,
            wanted: None,
            opened_key: None,
            view: None,
            view_sent: None,
            mail: None,
            mail_sent: None,
            next: 0,
        };
        Talks { agent, clock, heard: Mutex::new(None), state: Mutex::new(state), edition: std::sync::atomic::AtomicU64::new(0) }
    }

    pub fn listen(&self, heard: Arc<dyn Heard>) {
        *self.heard.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(heard);
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// Tells what happened, after the state is let go: a listener may ask for a snapshot.
    fn tell(&self, effects: Vec<Effect>) {
        if !effects.is_empty() {
            self.edition.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        }
        let heard = self.heard.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).clone();
        for effect in effects {
            match effect {
                Effect::Extract(id, path, transport) => {
                    let result = self.agent.extract(&path);
                    send(&transport, AssistantRequest::Extracted { id, result });
                }
                effect => {
                    let Some(heard) = &heard else { continue };
                    match effect {
                        Effect::Changed => heard.changed(),
                        Effect::TreeChanged => heard.tree_changed(),
                        Effect::Window(node) => heard.window(&node),
                        Effect::Transferred(to) => heard.transferred(to.as_deref()),
                        Effect::History(entries) => heard.history(&entries),
                        Effect::Extract(..) => {}
                    }
                }
            }
        }
    }

    // What is drawn.

    pub fn snapshot(&self) -> Snapshot {
        let state = self.state();
        let mut tasks: Vec<Talk> = state.talks.values().filter(|talk| talk.running).cloned().collect();
        // A task whose start is not known comes last.
        tasks.sort_by(|a, b| (a.started.is_none(), a.started, &a.key).cmp(&(b.started.is_none(), b.started, &b.key)));
        Snapshot {
            status: state.status.clone(),
            talk: state.shown(),
            tasks,
            choice: state.choice.clone(),
            catalog: state.catalog.clone(),
            catalog_problem: state.catalog_problem.clone(),
            draft: state.draft.clone(),
            is_started: state.transport.is_some(),
        }
    }

    pub fn is_started(&self) -> bool {
        self.state().transport.is_some()
    }

    pub fn status(&self) -> Status {
        self.state().status.clone()
    }

    pub fn activity_log(&self) -> Vec<ActivityEntry> {
        self.state().activity_log.clone()
    }

    /// Grows with everything that was told (`Heard`): unchanged, nothing is new to draw.
    pub fn edition(&self) -> u64 {
        self.edition.load(std::sync::atomic::Ordering::SeqCst)
    }

    /// The key of the conversation on screen ("tree", "node:<id>").
    pub fn shown_key(&self) -> String {
        self.state().shown_key.clone()
    }

    /// "Clear" of the Activity tab: the steps of the conversation on screen, and those of no conversation, go.
    pub fn clear_activity(&self) {
        {
            let mut state = self.state();
            let shown = state.shown_key.clone();
            state.activity_log.retain(|entry| entry.task.as_deref().is_some_and(|task| task != shown));
        }
        self.tell(vec![Effect::Changed]);
    }

    pub fn health(&self, talk: &Talk) -> TaskHealth {
        let now = self.state().now;
        TaskHealth::of(talk.last_sign, talk.confirmation.is_some(), now.max(talk.last_sign))
    }

    /// The task in progress in a node, for the mark beside it in the tree.
    pub fn task_in_node(&self, id: &str) -> Option<Talk> {
        self.state().talks.get(&format!("node:{id}")).filter(|talk| talk.running).cloned()
    }

    /// Moves on the time the tasks' health is judged at (silence sends nothing). True while a task is in progress:
    /// the application asks again a few seconds later.
    pub fn tick(&self) -> bool {
        let mut state = self.state();
        state.now = self.clock.now();
        let running = state.talks.values().any(|talk| talk.running);
        drop(state);
        if running {
            self.tell(vec![Effect::Changed]);
        }
        running
    }

    // The input.

    pub fn set_draft(&self, text: &str) {
        self.state().draft = text.to_string();
    }

    /// ↑ in the input: the prompt before, with what is being typed kept for the way back.
    pub fn earlier(&self) -> Option<String> {
        let mut state = self.state();
        let typed = state.draft.clone();
        let found = state.history.previous(&typed);
        if let Some(text) = &found {
            state.draft = text.clone();
        }
        found
    }

    /// ↓ in the input.
    pub fn later(&self) -> Option<String> {
        let mut state = self.state();
        let found = state.history.next();
        if let Some(text) = &found {
            state.draft = text.clone();
        }
        found
    }

    // Lifecycle.

    /// The settings are known (or were saved): the chosen model is read, for Settings, before the assistant shows.
    pub fn configure(&self) {
        let mut state = self.state();
        if state.transport.is_none()
            && let Ok(choice) = self.agent.choice()
        {
            state.choice = choice;
        }
    }

    /// Starts the agent's program if it is not running.
    pub fn start(&self) {
        let mut state = self.state();
        if state.transport.is_some() {
            return;
        }
        match self.agent.choice() {
            Err(problem) => state.status = Status::Failed(problem),
            Ok(None) => {
                state.choice = None;
                state.status = Status::NeedsModel;
                drop(state);
                self.load_catalog(false);
                self.tell(vec![Effect::Changed]);
                return;
            }
            Ok(choice) => {
                state.choice = choice;
                state.status = Status::Starting;
                state.generation += 1;
                match self.agent.start(state.generation) {
                    Ok(transport) => state.transport = Some(transport),
                    Err(problem) => state.status = Status::Failed(problem),
                }
            }
        }
        drop(state);
        self.tell(vec![Effect::Changed]);
    }

    pub fn restart(&self) {
        self.shut_down();
        self.start();
    }

    pub fn shut_down(&self) {
        let mut state = self.state();
        state.generation += 1;
        if let Some(transport) = state.transport.take() {
            transport.stop();
        }
        state.status = Status::Stopped;
        // Every answer in progress ends with the process, also those of nodes that are not on screen.
        state.cut_all("The assistant was started again: this answer was stopped.");
        state.opened_key = None;
        drop(state);
        self.tell(vec![Effect::Changed]);
    }

    /// The agent's program ended.
    pub fn exited(&self, generation: u64, code: i32, last_error: &str) {
        let mut state = self.state();
        if generation != state.generation {
            return;
        }
        state.transport = None;
        state.cut_all("The assistant stopped: this answer was not finished.");
        if !matches!(state.status, Status::Failed(_)) {
            state.status = Status::Failed(if last_error.is_empty() { format!("The assistant stopped (status {code}).") } else { format!("The assistant stopped: {last_error}") });
        }
        drop(state);
        self.tell(vec![Effect::Changed]);
    }

    // Focus.

    /// What the user has open in Documents or Files (`DocumentView::json`), told to the assistant by `send_view` a
    /// moment after it stops changing (scrolling gives many).
    pub fn set_view(&self, view: Option<Value>) {
        self.state().view = view;
    }

    pub fn send_view(&self) {
        self.state().send_view();
    }

    /// The email or conversation selected in Emails (`MailSelection::json`).
    pub fn set_mail_selection(&self, selection: Option<Value>) {
        let mut state = self.state();
        state.mail = selection;
        state.send_mail();
    }

    /// The node on screen: its conversation is shown at once. An answer being written in another goes on.
    pub fn set_focus(&self, item: Option<&TreeItem>) {
        let mut state = self.state();
        state.wanted = item.cloned();
        let key = key_of(item);
        let now = state.now;
        match state.talks.get_mut(&key) {
            Some(known) => known.focus = item.cloned(),
            None => {
                state.talks.insert(key.clone(), Talk::new(&key, item.cloned(), None, now));
            }
        }
        state.shown_key = key;
        state.open_wanted_if_free();
        drop(state);
        self.tell(vec![Effect::Changed]);
    }

    // Talking.

    /// Sends what is typed.
    pub fn send(&self) {
        let text = {
            let mut state = self.state();
            let text = trimmed(&state.draft).to_string();
            if text.is_empty() || state.status != Status::Ready || state.transport.is_none() {
                return;
            }
            state.draft.clear();
            text
        };
        self.ask(&text);
    }

    /// Asks the text in the conversation on screen. A ready prompt of the user's comes this way: what is being
    /// typed stays as it is.
    pub fn ask(&self, asked: &str) {
        let text = trimmed(asked).to_string();
        let mut state = self.state();
        if text.is_empty() || state.status != Status::Ready || state.transport.is_none() {
            return;
        }
        state.history.add(&text);
        let entries = state.history.entries().to_vec();
        let now = self.clock.now();
        let key = state.shown_key.clone();
        if !state.talks.contains_key(&key) {
            let talk = state.shown();
            state.talks.insert(key.clone(), talk);
        }
        let fresh = state.fresh(now);
        let mut asked = ActivityEntry::new(fresh, ActivityKind::Question, text.clone());
        asked.task = Some(key.clone());
        state.log(asked);
        let status = state.talks[&key].focus.as_ref().map(|focus| focus.status.clone().unwrap_or_default());
        let message = state.message(Role::User, text.clone(), Some(now), status);
        let talk = state.talks.get_mut(&key).expect("the conversation on screen is held");
        talk.messages.push(message);
        if !talk.running {
            talk.started = Some(now);
        }
        talk.running = true;
        talk.activity = "Thinking…".to_string();
        talk.last_sign = now;
        send(&state.transport, AssistantRequest::Ask { key, id: self.clock.id(), text });
        drop(state);
        self.tell(vec![Effect::History(entries), Effect::Changed]);
    }

    pub fn stop_answer(&self) {
        let key = self.state().shown_key.clone();
        self.stop(&key);
    }

    /// Stops the answer of a conversation, also of one that is not on screen.
    pub fn stop(&self, key: &str) {
        let state = self.state();
        send(&state.transport, AssistantRequest::Abort { key: key.to_string() });
    }

    fn free(state: &State) -> bool {
        state.status == Status::Ready && !state.talks.get(&state.shown_key).is_some_and(|talk| talk.running)
    }

    pub fn new_conversation(&self) {
        let mut state = self.state();
        if !Self::free(&state) {
            return;
        }
        let key = state.shown_key.clone();
        if let Some(talk) = state.talks.get_mut(&key) {
            talk.messages.clear();
        }
        send(&state.transport, AssistantRequest::New { key });
        drop(state);
        self.tell(vec![Effect::Changed]);
    }

    /// Opens an earlier conversation of the node; the open one goes into the history.
    pub fn resume(&self, conversation: &PastConversation) {
        let state = self.state();
        if Self::free(&state) {
            send(&state.transport, AssistantRequest::Resume { key: state.shown_key.clone(), id: conversation.id });
        }
    }

    /// The open conversation goes on about another node (none: the whole tree); that node's goes into its history.
    pub fn transfer(&self, to: Option<&TreeItem>) {
        let state = self.state();
        if Self::free(&state) && state.transport.is_some() {
            send(&state.transport, AssistantRequest::Transfer { key: state.shown_key.clone(), to: to.map(|item| Focus { id: item.id.clone(), path: item.path.clone() }) });
        }
    }

    /// Deletes an earlier conversation from the node's history.
    pub fn forget(&self, conversation: &PastConversation) {
        let state = self.state();
        if state.status == Status::Ready {
            send(&state.transport, AssistantRequest::Forget { key: state.shown_key.clone(), id: conversation.id });
        }
    }

    /// The user's answer to a confirmation. An answer the confirmation does not offer (the wider one for a send)
    /// is not passed on: false.
    pub fn answer(&self, confirmation: &PendingConfirmation, answer: ConfirmAnswer) -> bool {
        if !confirmation.offers(answer) {
            return false;
        }
        let mut state = self.state();
        send(&state.transport, AssistantRequest::Confirmed { id: confirmation.id.clone(), answer });
        let now = self.clock.now();
        for talk in state.talks.values_mut() {
            if talk.confirmation.as_ref() == Some(confirmation) {
                talk.confirmation = None;
                talk.last_sign = now;
            }
        }
        drop(state);
        self.tell(vec![Effect::Changed]);
        true
    }

    // The model.

    /// Asks the agent for its providers. `again` asks although there is a list: it stays shown until the new one
    /// comes. The call waits for the agent: the application runs it away from the thread that draws.
    pub fn load_catalog(&self, again: bool) {
        let request = {
            let mut state = self.state();
            if state.catalog.is_some() && !again {
                return;
            }
            state.catalog_request += 1;
            state.catalog_request
        };
        let answer = self.agent.catalog();
        let mut state = self.state();
        if request != state.catalog_request {
            return;
        }
        match answer {
            Ok(catalog) => {
                state.catalog = Some(catalog);
                state.catalog_problem = None;
            }
            Err(problem) => {
                state.catalog = None;
                state.catalog_problem = Some(problem);
            }
        }
        drop(state);
        self.tell(vec![Effect::Changed]);
    }

    pub fn choose(&self, provider: &str, model: &str) {
        let chosen = AssistantChoice::new(provider, model);
        if self.state().choice.as_ref() == Some(&chosen) {
            return;
        }
        match self.agent.store(&chosen) {
            Ok(()) => {
                self.state().choice = Some(chosen);
                self.restart_if_shown();
            }
            Err(problem) => {
                self.state().status = Status::Failed(format!("The model could not be saved: {problem}"));
                self.tell(vec![Effect::Changed]);
            }
        }
    }

    /// Settings were saved: the list of providers is asked again and a running assistant starts over with them.
    pub fn settings_changed(&self) {
        if let Ok(choice) = self.agent.choice() {
            self.state().choice = choice;
        }
        self.load_catalog(true);
        self.restart_if_shown();
    }

    /// Starts over when the assistant is on screen (running, waiting for a model, or failed); otherwise it starts
    /// when shown.
    fn restart_if_shown(&self) {
        let shown = {
            let state = self.state();
            state.transport.is_some() || state.status != Status::Stopped
        };
        if shown {
            self.restart();
        }
    }

    pub fn test(&self, provider: &str, model: &str) -> ModelTest {
        self.agent.test(provider, model)
    }

    // Events.

    /// One line the agent printed. A line of a program started before (another `generation`) is not heard, nor is
    /// a line that is not an event.
    pub fn line(&self, generation: u64, text: &str) {
        let mut state = self.state();
        if generation != state.generation {
            return;
        }
        let now = self.clock.now();
        let fresh = state.fresh(now);
        let Some(line) = AssistantLine::parse(text, fresh) else { return };
        let mut effects = vec![Effect::Changed];
        // The conversation the line is about; one the app does not hold is a task that went on by itself.
        let key = match &line.key {
            Some(key) => {
                if !state.talks.contains_key(key) {
                    state.talks.insert(key.clone(), Talk::new(key, None, line.node_path.clone(), now));
                }
                key.clone()
            }
            None => {
                let key = state.shown_key.clone();
                if !state.talks.contains_key(&key) {
                    let talk = state.shown();
                    state.talks.insert(key.clone(), talk);
                }
                key
            }
        };
        let sign = line.is_sign_of_life();
        if let Some(talk) = state.talks.get_mut(&key)
            && talk.running
            && sign
        {
            talk.last_sign = now;
        }
        match line.event {
            AssistantEvent::Ready { .. } => {
                state.status = Status::Ready;
                state.opened_key = None;
                state.open_wanted_if_free();
            }
            AssistantEvent::Opened { history, .. } => {
                // While its answer is written the app has the newer picture: what was said is not replaced.
                if !state.talks[&key].running {
                    let said: Vec<ChatMessage> = history
                        .into_iter()
                        .map(|HistoryItem { from_user, text, at, status }| state.message(if from_user { Role::User } else { Role::Assistant }, text, at, status))
                        .collect();
                    let talk = state.talks.get_mut(&key).expect("held");
                    // What the app said itself at the end (an answer that was stopped, a failure) is not in the
                    // agent's history.
                    let kept = talk.messages.iter().rev().take_while(|message| message.role == Role::Notice).count();
                    let notices = talk.messages.split_off(talk.messages.len() - kept);
                    talk.messages = said;
                    talk.messages.extend(notices);
                }
                state.talks.get_mut(&key).expect("held").past.clear();
                send(&state.transport, AssistantRequest::Past { key });
            }
            AssistantEvent::Shown { running, .. } => {
                let talk = state.talks.get_mut(&key).expect("held");
                if running && !talk.running {
                    talk.running = true;
                    talk.started = talk.started.or(Some(now));
                    talk.last_sign = now;
                }
            }
            AssistantEvent::Past(items) => state.talks.get_mut(&key).expect("held").past = items,
            AssistantEvent::Transferred { to } => {
                // The conversation left this node: the node it went to is opened, by selecting it.
                if key == "tree" {
                    let talk = state.talks.get_mut(&key).expect("held");
                    talk.messages.clear();
                    talk.past.clear();
                } else {
                    state.talks.remove(&key);
                }
                match &to {
                    Some(to) => {
                        state.talks.remove(&format!("node:{to}"));
                    }
                    None => {
                        state.talks.insert("tree".to_string(), Talk::new("tree", None, None, now));
                    }
                }
                state.opened_key = None;
                effects.push(Effect::Transferred(to));
                state.open_wanted_if_free();
            }
            AssistantEvent::RunStart => {
                let talk = state.talks.get_mut(&key).expect("held");
                talk.running = true;
                talk.streaming.clear();
                talk.started = talk.started.or(Some(now));
                talk.last_sign = now;
                if talk.activity.is_empty() {
                    talk.activity = "Thinking…".to_string();
                }
            }
            AssistantEvent::Tool { name } => state.talks.get_mut(&key).expect("held").activity = activity_for_tool(&name).to_string(),
            AssistantEvent::Progress { text } => state.talks.get_mut(&key).expect("held").activity = text,
            AssistantEvent::Text { delta, reset } => {
                let talk = state.talks.get_mut(&key).expect("held");
                if reset {
                    talk.streaming = delta;
                } else {
                    talk.streaming.push_str(&delta);
                }
                talk.activity.clear();
            }
            AssistantEvent::RunEnd { failure, answer } => {
                let last = trimmed(answer.as_deref().unwrap_or(&state.talks[&key].streaming)).to_string();
                let fresh = state.fresh(now);
                let mut ended = ActivityEntry::new(fresh, ActivityKind::RunEnd, failure.as_ref().map_or_else(|| "Answered".to_string(), |failure| format!("The answer stopped: {failure}")));
                ended.detail = last.clone();
                ended.ok = Some(failure.is_none());
                ended.task = Some(key.clone());
                state.log(ended);
                let mut said = Vec::new();
                if !last.is_empty() {
                    said.push(state.message(Role::Assistant, last, Some(now), None));
                }
                if let Some(failure) = failure {
                    said.push(state.message(Role::Notice, format!("The answer stopped: {failure}."), None, None));
                }
                state.talks.get_mut(&key).expect("held").messages.extend(said);
                state.cut(&key, None);
            }
            AssistantEvent::Extract { id, path } => effects.push(Effect::Extract(id, path, state.transport.clone())),
            AssistantEvent::Confirm { id, summary, once, web } => {
                let talk = state.talks.get_mut(&key).expect("held");
                talk.confirmation = Some(PendingConfirmation { id, summary, once, web });
                talk.activity = "Waiting for your approval".to_string();
            }
            AssistantEvent::Changed => effects.push(Effect::TreeChanged),
            AssistantEvent::Window { node } => {
                if !node.is_empty() {
                    effects.push(Effect::Window(node));
                }
            }
            AssistantEvent::Activity(mut entry) => {
                entry.task = line.key.clone();
                state.log(entry);
            }
            AssistantEvent::Error(message) => {
                let notice = state.message(Role::Notice, message.clone(), None, None);
                let fresh = state.fresh(now);
                let mut failed = ActivityEntry::new(fresh, ActivityKind::Error, message);
                failed.ok = Some(false);
                failed.task = line.key.clone();
                state.log(failed);
                let talk = state.talks.get_mut(&key).expect("held");
                talk.messages.push(notice);
                if talk.streaming.is_empty() && talk.confirmation.is_none() && talk.activity == "Thinking…" {
                    state.cut(&key, None);
                }
            }
            AssistantEvent::Fatal(message) => state.status = Status::Failed(message),
        }
        drop(state);
        self.tell(effects);
    }
}

/// What the panel says while a tool runs.
pub fn activity_for_tool(name: &str) -> &'static str {
    match name {
        "tree" => "Looking at the tree…",
        "node_details" => "Looking at a node…",
        "list_content" => "Listing what the case holds…",
        "read_notes" => "Reading the notes…",
        "search" => "Searching…",
        "read_document" => "Reading a document…",
        "read_email" => "Reading an email…",
        "read_attachment" => "Reading an attachment…",
        "read_meeting" => "Reading a meeting…",
        "search_mailbox" => "Searching your mailbox…",
        "read_mailbox_message" => "Reading a message in your mailbox…",
        "save_email" => "Saving an email into a case…",
        "make_folder" => "Making a folder…",
        "move_files" => "Moving files…",
        "copy_attachments" => "Copying attachments…",
        "unzip_file" => "Unpacking a ZIP file…",
        "zip_files" => "Making a ZIP file…",
        "release_node" => "Turning a node into a plain folder…",
        "make_node" => "Making a folder a node…",
        "write_document" => "Writing a document…",
        "make_office_document" => "Making an Office document…",
        "use_skill" => "Reading a skill…",
        "build_deck" => "Building the deck…",
        "look_at_deck" => "Looking at the slides…",
        "look_at_pages" => "Looking at the pages…",
        "save_page_pictures" => "Saving pictures of the pages…",
        "write_work_file" => "Writing a working file…",
        "clear_work_folder" => "Clearing the working folder…",
        "export_deck" => "Exporting the deck…",
        "add_note" => "Adding a note…",
        "create_node" => "Creating a node…",
        "rename_node" => "Renaming a node…",
        "move_node" => "Moving a node…",
        "update_node" => "Changing a node…",
        "add_reference" | "remove_reference" => "Changing references…",
        _ => "Working…",
    }
}
