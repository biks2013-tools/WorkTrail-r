//! The assistant as the application draws it: the conversation of the node in view, the questions it asks before a
//! change, the tasks in progress, earlier conversations, and the Activity log. One pane, shown in the main window's
//! side panel or in a window of its own; everything it shows and does is the one assistant's (`Talks`), which the
//! desk holds for the whole application.

use crate::owned;
use crate::shell::when;
use gpui_kit::base::Root;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::InputEvent;
use gpui_kit::component::spinner::Spinner;
use gpui_kit::component::popover::Popover;

use gpui_kit::component::input::*;
use gpui_kit::component::menu::DropdownMenu as _;
use gpui_kit::component::{ActiveTheme as _, Disableable as _, Selectable as _, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::time::Duration;
use worktrail_view::activity::{ActivityEntry, ActivityKind};
use worktrail_view::assistant::talks::{Key, PendingConfirmation, Role, Snapshot, Status, Talk};
use worktrail_view::assistant::{ConfirmAnswer, PastConversation, TaskHealth};
use worktrail_view::desk::Desk;
use worktrail_view::explorer::all_nodes;
use worktrail_view::memory::{Store, StoredValue};
use worktrail_view::models::*;
use worktrail_view::sheets::AssistantPlacement;
use worktrail_view::shortcuts::ShortcutAction;
use worktrail_view::workspace::Workspace;

pub const KIND: &str = "assistant";

/// What the pane keeps in the application's preferences.
pub const TAB_KEY: &str = "assistant.tab";
pub const PINNED_KEY: &str = "assistant.window.pinned";
pub const CLI_KEY: &str = "assistant.activity.cli";
pub const FOLLOW_KEY: &str = "assistant.activity.follow";

actions!(worktrail, [AssistantYes, AssistantNo]);

/// Something asked from a menu of the pane: the model ("model:<provider>|<model>"), a ready prompt ("ask:<n>"),
/// "settings", "project-prompts", "move", "window", "back".
#[derive(Clone, PartialEq, Debug, Action)]
#[action(namespace = worktrail, no_json)]
pub struct AssistantDo {
    pub what: SharedString,
}

fn asks(what: impl Into<String>) -> Box<dyn Action> {
    Box::new(AssistantDo { what: what.into().into() })
}

/// Moving the conversation to another node: the node chosen, or the whole tree.
struct Moving {
    to_tree: bool,
    target: Option<String>,
    filter: Entity<InputState>,
}

pub struct AssistantPane {
    desk: Arc<Desk>,
    owner: String,
    model: Arc<Workspace>,
    /// In a window of its own, not in the main window's panel.
    detached: bool,
    input: Entity<TextareaState>,
    /// What the input held when it was last compared with the assistant's draft.
    typed: String,
    keys: FocusHandle,
    activity: bool,
    tasks_open: bool,
    history_open: bool,
    opened: HashSet<u64>,
    show_cli: bool,
    follow: bool,
    pinned: bool,
    /// The ready prompts of the conversation's node, and what they were read for.
    prompts: Result<Vec<PromptItem>, String>,
    prompts_for: Option<(String, u64)>,
    forgetting: Option<PastConversation>,
    moving: Option<Moving>,
    seen: u64,
    bottom: ScrollHandle,
    log_bottom: ScrollHandle,
    titled: String,
    _held: Vec<Subscription>,
    _poll: Task<()>,
}

#[derive(Default)]
struct Opened(HashMap<String, (WindowHandle<Root>, Entity<AssistantPane>)>);

/// The owners whose window is being opened: opening takes a moment, and is not asked twice meanwhile.
#[derive(Default)]
struct Opening(HashSet<String>);

impl Global for Opening {}

impl Global for Opened {}

/// The assistant's own window of a main window, when it is open.
pub fn of(owner: &str, cx: &App) -> Option<(WindowHandle<Root>, Entity<AssistantPane>)> {
    owned::owned(owner, KIND, cx)?;
    cx.try_global::<Opened>()?.0.get(owner).cloned()
}

fn forget(owner: &str, cx: &mut App) {
    owned::owned_gone(owner, KIND, cx);
    cx.default_global::<Opened>().0.remove(owner);
}

/// Opens the assistant's own window for a main window, or brings it to the front.
pub fn open_window(desk: Arc<Desk>, owner: String, cx: &mut App) {
    if let Some((window, _)) = of(&owner, cx)
        && window.update(cx, |_, window, _| window.activate_window()).is_ok()
    {
        return;
    }
    if !cx.default_global::<Opening>().0.insert(owner.clone()) {
        return;
    }
    let store = cx.global::<crate::keys::Keys>().store();
    let bounds = owned::opening(owned::ASSISTANT, &store, None, size(px(480.), px(720.)), cx);
    // Pinned, it stays in front of the other windows (a window's kind is given when it is made).
    let kind = if flag(&store, PINNED_KEY, false) { WindowKind::Floating } else { WindowKind::Normal };
    let options = WindowOptions { kind, window_bounds: Some(WindowBounds::Windowed(bounds)), window_min_size: Some(size(px(380.), px(420.))), titlebar: Some(TitlebarOptions { title: Some("WorkTrail Assistant".into()), ..Default::default() }), ..Default::default() };
    let owner_after = owner.clone();
    let opened = cx.open_window(options, move |window, cx| {
        let view = cx.new(|cx| AssistantPane::new(desk, &owner, true, window, cx));
        cx.new(|cx| Root::new(view, window, cx))
    });
    let waited = owner_after.clone();
    cx.spawn(async move |cx| {
        if let Err(error) = opened.await {
            eprintln!("worktrail-app: the assistant's window: {error}");
        }
        let _ = cx.update(|cx| cx.default_global::<Opening>().0.remove(&waited));
    })
    .detach();
}

/// Closes the assistant's own window of a main window, if it has one.
pub fn close_window(owner: &str, cx: &mut App) {
    let Some((window, _)) = of(owner, cx) else { return };
    forget(owner, cx);
    cx.defer(move |cx| {
        let _ = window.update(cx, |_, window, _| window.remove_window());
    });
}

fn flag(store: &Arc<dyn Store>, key: &str, otherwise: bool) -> bool {
    store.flag(key).unwrap_or(otherwise)
}

fn clock(at: jiff::Timestamp) -> String {
    jiff::tz::TimeZone::system().to_datetime(at).strftime("%H:%M:%S").to_string()
}

fn duration(ms: i64) -> String {
    if ms < 1000 { format!("{ms} ms") } else { format!("{:.1} s", ms as f64 / 1000.) }
}

/// The line of a step of the Activity log.
fn step(entry: &ActivityEntry) -> String {
    match entry.kind {
        ActivityKind::Question => format!("You asked: {}", entry.title),
        ActivityKind::ToolStart => format!("{} — called", entry.title),
        ActivityKind::ToolEnd if entry.ok == Some(false) => format!("{} — failed", entry.title),
        ActivityKind::ToolEnd => format!("{} — done", entry.title),
        _ => entry.title.clone(),
    }
}

/// The icon of a step, as the Swift app's symbols.
fn mark(entry: &ActivityEntry) -> gpui_kit::assets::IconName {
    use gpui_kit::assets::IconName as I;
    let failed = entry.ok == Some(false);
    match entry.kind {
        ActivityKind::Question => I::MessageSquare,
        ActivityKind::RunEnd | ActivityKind::ToolEnd if failed => I::CircleX,
        ActivityKind::RunEnd | ActivityKind::ToolEnd => I::CircleCheck,
        ActivityKind::ToolStart => I::Play,
        ActivityKind::Cli => I::SquareTerminal,
        ActivityKind::ApprovalAsked => I::Hand,
        ActivityKind::Approval if failed => I::Ban,
        ActivityKind::Approval => I::Check,
        ActivityKind::Refused => I::Ban,
        ActivityKind::Extract => I::FileText,
        ActivityKind::Usage => I::ChartPie,
        ActivityKind::Error => I::TriangleAlert,
        _ => I::Dash,
    }
}

/// "For 3 min · Reading an email…", "… · waits for your approval", "… · nothing came from it for 2 min: it may be stuck".
fn state_of(talk: &Talk, health: TaskHealth, now: jiff::Timestamp) -> String {
    let running = talk.started.map_or("In progress".to_string(), |started| format!("For {}", TaskHealth::span(now.duration_since(started).as_secs())));
    match health {
        TaskHealth::Working if talk.activity.is_empty() => format!("{running} · writing the answer"),
        TaskHealth::Working => format!("{running} · {}", talk.activity),
        TaskHealth::Waiting => format!("{running} · waits for your approval"),
        TaskHealth::Quiet { seconds } => format!("{running} · nothing came from it for {}: it may be stuck{}", TaskHealth::span(seconds), if talk.activity.is_empty() { String::new() } else { format!(" (last: {})", talk.activity) }),
    }
}

impl AssistantPane {
    pub fn new(desk: Arc<Desk>, owner: &str, detached: bool, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let model = desk.model(owner);
        let store = cx.global::<crate::keys::Keys>().store();
        let input = cx.new(|cx| TextareaState::new(window, cx).auto_grow(1, 14).submit_on_enter(true).placeholder("Ask the assistant  (↑ ↓ earlier prompts, ⇧↩ new line)"));
        let handle = window.window_handle();
        let mut held = vec![cx.subscribe_in(&input, window, |this: &mut AssistantPane, field, event: &InputEvent, window, cx| match event {
            InputEvent::Change => {
                let value = field.read(cx).value().to_string();
                if value != this.typed {
                    this.typed = value.clone();
                    this.desk.assistant().set_draft(&value);
                }
            }
            InputEvent::PressEnter { secondary: false, shift: false } => this.send(window, cx),
            // ⌘Return: yes to what the assistant asks, if it asks anything (the input's own key for it).
            InputEvent::PressEnter { secondary: true, .. } => {
                this.took_key(true, cx);
            }
            _ => {}
        })];
        if detached {
            owned::owned_appeared(owner, KIND, handle, cx);
            held.push(cx.observe_window_bounds(window, |_, window, cx| {
                let store = cx.global::<crate::keys::Keys>().store();
                owned::keep(owned::ASSISTANT, &store, window, cx);
            }));
            // Closed by its own button while the assistant is in it: the assistant is hidden.
            let (gone, desk_then) = (owner.to_string(), desk.clone());
            window.on_window_should_close(cx, move |_, cx| {
                forget(&gone, cx);
                if let Some(model) = desk_then.existing(&gone).filter(|model| model.view().assistant_placement == AssistantPlacement::Window) {
                    model.set_assistant_placement(AssistantPlacement::Hidden);
                }
                true
            });
            let view = cx.entity();
            if let Some(window) = handle.downcast::<Root>() {
                cx.default_global::<Opened>().0.insert(owner.to_string(), (window, view));
            }
        }
        let poll = cx.spawn(async move |this, cx| {
            let mut beat = 0u32;
            loop {
                cx.background_executor().timer(Duration::from_millis(30)).await;
                beat += 1;
                if this.update(cx, |this, cx| this.tick(beat.is_multiple_of(100), cx)).is_err() {
                    break;
                }
            }
        });
        let activity = store.text(TAB_KEY).as_deref() == Some("activity");
        AssistantPane { desk, owner: owner.to_string(), model, detached, input, typed: String::new(), keys: cx.focus_handle(), activity, tasks_open: false, history_open: false, opened: HashSet::new(), show_cli: flag(&store, CLI_KEY, true), follow: flag(&store, FOLLOW_KEY, true), pinned: flag(&store, PINNED_KEY, false), prompts: Ok(Vec::new()), prompts_for: None, forgetting: None, moving: None, seen: u64::MAX, bottom: ScrollHandle::new(), log_bottom: ScrollHandle::new(), titled: String::new(), _held: held, _poll: poll }
    }

    fn talks(&self) -> &Arc<worktrail_view::assistant::talks::Talks> {
        self.desk.assistant()
    }

    /// Draws again when the assistant told something; now and then moves on the time the tasks are judged at. Its
    /// own window closes itself when its main window is gone.
    fn tick(&mut self, slow: bool, cx: &mut Context<Self>) {
        if self.detached && !self.desk.open().contains(&self.owner) {
            return close_window(&self.owner.clone(), cx);
        }
        if slow {
            self.talks().tick();
        }
        self.look(cx);
    }

    /// Takes what is new: for a test too, which has no clock to wait on.
    pub fn look(&mut self, cx: &mut Context<Self>) {
        let edition = self.talks().edition();
        if edition != self.seen {
            self.seen = edition;
            if self.follow {
                self.bottom.scroll_to_bottom();
                self.log_bottom.scroll_to_bottom();
            }
            cx.notify();
        }
    }

    pub fn shows_activity(&self) -> bool {
        self.activity
    }

    fn keep_flag(&self, key: &str, value: bool, cx: &App) {
        let _ = cx.global::<crate::keys::Keys>().store().put(key, StoredValue::Flag(value));
    }

    /// The Activity tab or the conversation; kept for the next start.
    pub fn show_activity(&mut self, activity: bool, cx: &mut Context<Self>) {
        self.activity = activity;
        let _ = cx.global::<crate::keys::Keys>().store().put(TAB_KEY, StoredValue::Text(if activity { "activity" } else { "chat" }.to_string()));
        cx.notify();
    }

    pub fn toggle_tasks(&mut self, cx: &mut Context<Self>) {
        (self.tasks_open, self.history_open) = (!self.tasks_open, false);
        cx.notify();
    }

    pub fn toggle_history(&mut self, cx: &mut Context<Self>) {
        (self.history_open, self.tasks_open) = (!self.history_open, false);
        cx.notify();
    }

    fn send(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.talks().send();
        self.sync_input(window, cx);
    }

    /// The input shows the assistant's draft: after a sending it is empty, "Ask the Assistant…" of a page writes it.
    fn sync_input(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let draft = self.talks().snapshot().draft;
        if draft != self.typed {
            self.typed = draft.clone();
            self.input.update(cx, |field, cx| field.set_value(draft, window, cx));
        }
    }

    /// ↑ on the first line and ↓ on the last walk through the prompts sent before. False: the key is the field's.
    fn walk(&mut self, earlier: bool, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let (line, lines) = {
            let field = self.input.read(cx);
            (field.cursor_position().line as usize, field.value().split('\n').count())
        };
        if (earlier && line > 0) || (!earlier && line + 1 < lines) {
            return false;
        }
        let Some(text) = (if earlier { self.talks().earlier() } else { self.talks().later() }) else { return earlier };
        self.typed = text.clone();
        self.talks().set_draft(&text);
        self.input.update(cx, |field, cx| field.set_value(text, window, cx));
        true
    }

    /// Return and Escape when the keys are the pane's, not a text field's: the question that is open takes them.
    /// False: nothing of the pane's was waiting for the key.
    pub fn took_key(&mut self, yes: bool, cx: &mut Context<Self>) -> bool {
        if let Some(conversation) = self.forgetting.take() {
            if yes {
                self.talks().forget(&conversation);
            }
        } else if self.moving.is_some() {
            if yes {
                return self.do_move(cx);
            }
            self.moving = None;
        } else if let Some(confirmation) = self.talks().snapshot().talk.confirmation {
            self.talks().answer(&confirmation, if yes { ConfirmAnswer::Allow } else { ConfirmAnswer::Deny });
        } else {
            return false;
        }
        cx.notify();
        true
    }

    /// Whether the keys are the pane's own (a click on it gave them), not a field's of it.
    pub fn has_keys(&self, window: &Window) -> bool {
        self.keys.is_focused(window)
    }

    fn do_move(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(moving) = &self.moving else { return false };
        let here = self.talks().snapshot().talk.focus.map(|focus| focus.id);
        if moving.to_tree {
            if here.is_none() {
                return true;
            }
            self.talks().transfer(None);
        } else {
            let Some(target) = all_nodes(&self.model.view().roots).into_iter().find(|node| Some(&node.id) == moving.target.as_ref()) else { return true };
            self.talks().transfer(Some(&target));
        }
        self.moving = None;
        cx.notify();
        true
    }

    /// What a menu of the pane asked.
    pub fn act(&mut self, what: &str, window: &mut Window, cx: &mut Context<Self>) {
        match what {
            "settings" => crate::settings::open(cx),
            "project-prompts" => owned::forward(&self.owner, Box::new(crate::keys::Operate::of(ShortcutAction::ProjectSettings)), cx),
            "move" => {
                let filter = cx.new(|cx| InputState::new(window, cx).placeholder("Filter"));
                self.moving = Some(Moving { to_tree: false, target: None, filter });
            }
            "window" => self.model.set_assistant_placement(AssistantPlacement::Window),
            "back" => self.model.set_assistant_placement(AssistantPlacement::Panel),
            _ => {
                if let Some(ix) = what.strip_prefix("ask:").and_then(|ix| ix.parse::<usize>().ok()) {
                    if let Some(prompt) = self.prompts.as_ref().ok().and_then(|all| all.get(ix)) {
                        self.talks().ask(&prompt.text);
                    }
                } else if let Some((provider, model)) = what.strip_prefix("model:").and_then(|pair| pair.split_once('|')) {
                    let (talks, provider, model) = (self.talks().clone(), provider.to_string(), model.to_string());
                    cx.background_spawn(async move { talks.choose(&provider, &model) }).detach();
                }
            }
        }
        cx.notify();
    }

    /// Reads the ready prompts of the conversation's node when it changed, or when the prompts were edited.
    fn load_prompts(&mut self, seen: &Snapshot, cx: &mut Context<Self>) {
        let wanted = (seen.talk.key.clone(), self.desk.prompts_edition());
        if self.prompts_for.as_ref() == Some(&wanted) || !matches!(seen.status, Status::Ready) {
            return;
        }
        self.prompts_for = Some(wanted.clone());
        let (model, focus) = (self.model.clone(), seen.talk.focus.clone());
        let read = cx.background_spawn(async move { model.prompts(focus.as_ref()).map(|list| list.offered(focus.is_some())).map_err(|problem| problem.message) });
        cx.spawn(async move |this, cx| {
            let prompts = read.await;
            let _ = this.update(cx, |this, cx| {
                if this.prompts_for.as_ref() == Some(&wanted) {
                    this.prompts = prompts;
                    cx.notify();
                }
            });
        })
        .detach();
    }

    fn header(&self, seen: &Snapshot, cx: &mut Context<Self>) -> Div {
        let theme = cx.theme().clone();
        let ready = matches!(seen.status, Status::Ready);
        let log = self.talks().activity_log().len();
        let attention = seen.tasks.iter().any(|talk| !matches!(self.talks().health(talk), TaskHealth::Working));
        let named = seen.choice.as_ref().map_or("none".to_string(), |choice| choice.model.clone());
        // The model: a submenu per provider that is set up, its models in it, the one in use checked.
        let models = |menu: gpui_kit::component::menu::PopupMenu, seen: &Snapshot, window: &mut Window, cx: &mut Context<gpui_kit::component::menu::PopupMenu>| {
            let mut menu = menu;
            for provider in seen.catalog.iter().flat_map(|catalog| catalog.providers.iter()).filter(|provider| provider.configured) {
                let (provider, choice) = (provider.clone(), seen.choice.clone());
                menu = menu.submenu(provider.name.clone(), window, cx, move |menu, _, _| {
                    provider.models.iter().fold(menu, |menu, model| {
                        let current = choice.as_ref().is_some_and(|choice| choice.provider == provider.id && choice.model == model.id);
                        menu.menu_with_check(model.name.clone(), current, asks(format!("model:{}|{}", provider.id, model.id)))
                    })
                });
            }
            menu.separator().menu("Providers and Keys…", asks("settings"))
        };
        let title = seen.talk.title();
        let place = seen.talk.place();
        let mut line = h_flex().gap_1().px_2().py_1().border_b_1().border_color(theme.border).flex_wrap().child(
            v_flex().id("assistant-title").test_support().aria_label(format!("{title} · {place}")).flex_1().min_w(px(90.)).child(div().truncate().font_weight(FontWeight::SEMIBOLD).child(title)).child(div().truncate().text_xs().text_color(theme.muted_foreground).child(place)).on_click(cx.listener(|this, _, window, cx| window.focus(&this.keys, cx))),
        );
        line = line
            .child(Button::new("assistant-tab").ghost().small().label(if self.activity { "Conversation".to_string() } else if log > 0 { format!("Activity ({log})") } else { "Activity".to_string() }).on_click(cx.listener(|this, _, _, cx| this.show_activity(!this.activity, cx))))
            // Tasks and earlier conversations open over the pane, as the Swift app's popovers.
            .child({
                let pane = cx.entity().downgrade();
                let body = std::cell::RefCell::new(self.tasks_open.then(|| self.tasks(seen, cx).w(px(400.)).into_any_element()));
                Popover::new("tasks-popover")
                    .anchor(Anchor::TopRight)
                    .open(self.tasks_open)
                    .on_open_change(move |open, _, cx| {
                        let _ = pane.update(cx, |pane, cx| {
                            (pane.tasks_open, pane.history_open) = (*open, false);
                            cx.notify();
                        });
                    })
                    .trigger(Button::new("assistant-tasks").ghost().small().label(format!("{}Tasks{}", if attention { "⚠ " } else { "" }, if seen.tasks.is_empty() { String::new() } else { format!(" ({})", seen.tasks.len()) })))
                    .content(move |_, _, _| body.borrow_mut().take().unwrap_or_else(|| div().into_any_element()))
            })
            .child({
                let pane = cx.entity().downgrade();
                let body = std::cell::RefCell::new(self.history_open.then(|| self.history(seen, cx).w(px(400.)).into_any_element()));
                Popover::new("history-popover")
                    .anchor(Anchor::TopRight)
                    .open(self.history_open && ready)
                    .on_open_change(move |open, _, cx| {
                        let _ = pane.update(cx, |pane, cx| {
                            (pane.history_open, pane.tasks_open) = (*open, false);
                            cx.notify();
                        });
                    })
                    .trigger(Button::new("assistant-history").ghost().small().label("Earlier").disabled(!ready))
                    .content(move |_, _, _| body.borrow_mut().take().unwrap_or_else(|| div().into_any_element()))
            })
            .child(Button::new("assistant-new").icon(gpui_kit::assets::IconName::SquarePen).ghost().small().label("New").disabled(!ready || seen.talk.running).on_click(cx.listener(|this, _, _, cx| {
                this.talks().new_conversation();
                cx.notify();
            })));
        let shown = seen.clone();
        if self.detached {
            line = line
                .child(Button::new("assistant-model").ghost().small().label(named).dropdown_menu(move |menu, window, cx| models(menu, &shown, window, cx)))
                .child(Button::new("assistant-move").ghost().small().label("Move…").on_click(cx.listener(|this, _, window, cx| this.act("move", window, cx))))
                .child(Button::new("assistant-pin").ghost().small().selected(self.pinned).label(if self.pinned { "Pinned" } else { "Pin" }).on_click(cx.listener(|this, _, _, cx| {
                    this.pinned = !this.pinned;
                    this.keep_flag(PINNED_KEY, this.pinned, cx);
                    // The window is made again with its new kind: its main window opens it again at once, where it was.
                    let owner = this.owner.clone();
                    close_window(&owner, cx);
                    cx.notify();
                })))
                .child(Button::new("assistant-back").ghost().small().label("Put Back").on_click(cx.listener(|this, _, window, cx| this.act("back", window, cx))));
        } else {
            line = line.child(Button::new("assistant-more").ghost().small().label("…").dropdown_menu(move |menu, window, cx| {
                let menu = menu.menu(format!("Model: {named}"), asks("settings")).separator();
                models(menu, &shown, window, cx).separator().menu("Move This Conversation to Another Node…", asks("move")).menu("Open the Assistant in Its Own Window", asks("window"))
            }));
        }
        line
    }

    fn tasks(&self, seen: &Snapshot, cx: &mut Context<Self>) -> Div {
        let theme = cx.theme().clone();
        let title = if seen.tasks.is_empty() { "No task is in progress".to_string() } else { format!("Tasks in progress ({})", seen.tasks.len()) };
        let mut card = v_flex().border_b_1().border_color(theme.border).bg(theme.muted.opacity(0.5)).child(div().id("tasks-title").test_support().aria_label(title.clone()).px_3().py_1().font_weight(FontWeight::SEMIBOLD).child(title));
        if seen.tasks.is_empty() {
            return card.child(div().px_3().pb_2().text_sm().text_color(theme.muted_foreground).child("Ask the assistant something in a node, then go on in another: what is in progress is listed here."));
        }
        let now = jiff::Timestamp::now();
        let on_screen = self.talks().shown_key();
        for (ix, talk) in seen.tasks.iter().enumerate() {
            let health = self.talks().health(talk);
            let state = state_of(talk, health, now);
            let here = talk.key == on_screen;
            let place = if talk.node_id().is_some() { talk.place() } else { String::new() };
            let said = [Some(talk.title()), here.then(|| "on screen".to_string()), (!place.is_empty()).then_some(place.clone()), Some(talk.question().to_string()), Some(state.clone())].into_iter().flatten().collect::<Vec<_>>().join(" · ");
            let (node, key) = (talk.node_id().map(str::to_string), talk.key.clone());
            card = card.child(
                h_flex()
                    .items_start()
                    .gap_2()
                    .px_3()
                    .py_1()
                    .border_t_1()
                    .border_color(theme.border)
                    .child(div().w(px(16.)).child(match health {
                        TaskHealth::Working => "◌",
                        TaskHealth::Waiting => "✋",
                        TaskHealth::Quiet { .. } => "⚠",
                    }))
                    .child(
                        v_flex()
                            .id(SharedString::from(format!("task-{ix}")))
                            .test_support()
                            .aria_label(said)
                            .flex_1()
                            .min_w_0()
                            .cursor_pointer()
                            .child(h_flex().gap_2().child(div().truncate().font_weight(FontWeight::SEMIBOLD).child(talk.title())).when(here, |row| row.child(div().text_xs().text_color(theme.muted_foreground).child("on screen"))))
                            .when(!place.is_empty(), |row| row.child(div().truncate().text_xs().text_color(theme.muted_foreground).child(place)))
                            .child(div().text_sm().child(talk.question().to_string()))
                            .child(div().text_xs().text_color(if matches!(health, TaskHealth::Working) { theme.muted_foreground } else { theme.warning }).child(state))
                            // Shows that node and its conversation.
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.tasks_open = false;
                                this.model.assistant_moved(node.as_deref());
                                cx.notify();
                            })),
                    )
                    .child(Button::new(SharedString::from(format!("task-stop-{ix}"))).ghost().small().label("Stop").on_click(cx.listener(move |this, _, _, cx| {
                        this.talks().stop(&key);
                        cx.notify();
                    }))),
            );
        }
        card
    }

    fn history(&self, seen: &Snapshot, cx: &mut Context<Self>) -> Div {
        let theme = cx.theme().clone();
        let mut card = v_flex().border_b_1().border_color(theme.border).bg(theme.muted.opacity(0.5)).child(div().id("history-title").test_support().aria_label("Earlier conversations").px_3().py_1().font_weight(FontWeight::SEMIBOLD).child("Earlier conversations"));
        if seen.talk.past.is_empty() {
            let none = "None yet. When you start a new conversation, this one is kept here until you delete it.";
            return card.child(div().id("history-none").test_support().aria_label(none).px_3().pb_2().text_sm().text_color(theme.muted_foreground).child(none));
        }
        for (ix, conversation) in seen.talk.past.iter().enumerate() {
            let facts = format!("{} · {} question{}", conversation.started.map(|at| when(Some(&at.to_string()))).unwrap_or_default(), conversation.questions, if conversation.questions == 1 { "" } else { "s" });
            let (open, delete) = (conversation.clone(), conversation.clone());
            card = card.child(
                h_flex()
                    .id(SharedString::from(format!("past-{ix}")))
                    .test_support()
                    .aria_label(format!("{} · {} questions", conversation.title, conversation.questions))
                    .gap_2()
                    .px_3()
                    .py_1()
                    .border_t_1()
                    .border_color(theme.border)
                    .child(v_flex().flex_1().min_w_0().child(div().truncate().child(conversation.title.clone())).child(div().text_xs().text_color(theme.muted_foreground).child(facts)))
                    .child(Button::new(SharedString::from(format!("past-open-{ix}"))).ghost().small().label("Open").disabled(seen.talk.running).on_click(cx.listener(move |this, _, _, cx| {
                        this.talks().resume(&open);
                        this.history_open = false;
                        cx.notify();
                    })))
                    .child(Button::new(SharedString::from(format!("past-delete-{ix}"))).ghost().small().label("Delete…").on_click(cx.listener(move |this, _, window, cx| {
                        this.forgetting = Some(delete.clone());
                        window.focus(&this.keys, cx);
                        cx.notify();
                    }))),
            );
        }
        card
    }

    /// The question before a conversation is deleted, and the sheet that moves one.
    fn asked(&self, seen: &Snapshot, cx: &mut Context<Self>) -> Option<Div> {
        let theme = cx.theme().clone();
        let buttons = |yes: &'static str, able: bool, cx: &mut Context<Self>| {
            h_flex()
                .gap_2()
                .justify_end()
                .child(Button::new("asked-no").ghost().small().label("Cancel").on_click(cx.listener(|this, _, _, cx| {
                    this.took_key(false, cx);
                })))
                .child(Button::new("asked-yes").primary().small().label(yes).disabled(!able).on_click(cx.listener(|this, _, _, cx| {
                    this.took_key(true, cx);
                })))
        };
        let card = || v_flex().gap_2().p_3().border_b_1().border_color(theme.border).bg(theme.warning.opacity(0.12));
        if let Some(conversation) = &self.forgetting {
            return Some(card().child(div().id("asked-title").test_support().aria_label("Delete this conversation?").font_weight(FontWeight::SEMIBOLD).child("Delete this conversation?")).child(div().text_sm().child(format!("\"{}\" will no longer be listed or opened again.", conversation.title))).child(buttons("Delete", true, cx)));
        }
        let moving = self.moving.as_ref()?;
        let here = seen.talk.focus.as_ref().map(|focus| focus.id.clone());
        let filter = moving.filter.read(cx).value().to_lowercase();
        let nodes: Vec<TreeItem> = all_nodes(&self.model.view().roots).into_iter().filter(|node| Some(&node.id) != here.as_ref()).filter(|node| filter.is_empty() || node.path.to_lowercase().contains(&filter)).collect();
        let able = if moving.to_tree { here.is_some() } else { moving.target.is_some() };
        let mut list = v_flex().id("move-nodes").h(px(180.)).overflow_y_scroll().border_1().border_color(theme.border).rounded_md();
        for (ix, node) in nodes.into_iter().enumerate() {
            let chosen = moving.target.as_ref() == Some(&node.id);
            let id = node.id.clone();
            list = list.child(div().id(SharedString::from(format!("move-node-{ix}"))).test_support().aria_label(format!("{}{}", node.path, if chosen { " · chosen" } else { "" })).px_2().py_1().cursor_pointer().when(chosen, |row| row.bg(theme.accent)).when(moving.to_tree, |row| row.opacity(0.5)).child(node.path.clone()).on_click(cx.listener(move |this, _, window, cx| {
                if let Some(moving) = &mut this.moving
                    && !moving.to_tree
                {
                    moving.target = Some(id.clone());
                }
                window.focus(&this.keys, cx);
                cx.notify();
            })));
        }
        Some(
            card()
                .child(div().id("asked-title").test_support().aria_label("Move this conversation to another node").font_weight(FontWeight::SEMIBOLD).child("Move this conversation to another node"))
                .child(div().text_sm().text_color(theme.muted_foreground).child("It goes on there, with all that was said. The conversation that node has now is kept in its History."))
                .child(h_flex().child(Button::new("move-tree").ghost().small().label(format!("{} The whole tree", if moving.to_tree { "☑" } else { "☐" })).disabled(here.is_none()).on_click(cx.listener(|this, _, window, cx| {
                    if let Some(moving) = &mut this.moving {
                        moving.to_tree = !moving.to_tree;
                    }
                    window.focus(&this.keys, cx);
                    cx.notify();
                }))))
                .child(Input::new(&moving.filter).id("move-filter").small())
                .child(list)
                .child(buttons("Move", able, cx)),
        )
    }

    /// What the assistant asks before a change, a sending or a visit to the web.
    fn approval(&self, confirmation: &PendingConfirmation, cx: &mut Context<Self>) -> Stateful<Div> {
        let theme = cx.theme().clone();
        let mut card = v_flex().id("approval-card").gap_2().p_3().border_t_1().border_color(theme.border).bg(theme.warning.opacity(0.12)).on_click(cx.listener(|this, _, window, cx| window.focus(&this.keys, cx))).child(div().id("approval").test_support().aria_label(confirmation.title()).font_weight(FontWeight::SEMIBOLD).child(confirmation.title()));
        if confirmation.web {
            card = card.child(div().text_xs().text_color(theme.muted_foreground).child("What is shown below leaves this Mac. Check that it holds nothing of your cases that should stay here."));
        }
        card = card.child(div().text_xs().text_color(theme.muted_foreground).child("⌘↩ allows · Esc denies"));
        card = card.child(div().id("approval-summary").test_support().aria_label(confirmation.summary.clone()).max_h(px(220.)).overflow_y_scroll().text_sm().child(confirmation.summary.clone()));
        let mut row = h_flex().gap_2().justify_end();
        for button in confirmation.buttons() {
            let (asked, answer) = (confirmation.clone(), button.answer);
            let id = match button.answer {
                ConfirmAnswer::Deny => "approval-deny",
                ConfirmAnswer::AllowAll => "approval-all",
                _ => "approval-allow",
            };
            let one = Button::new(id).small().label(button.title).on_click(cx.listener(move |this, _, _, cx| {
                this.talks().answer(&asked, answer);
                cx.notify();
            }));
            row = row.child(if button.key == Some(Key::Return) { one.primary() } else { one.ghost() });
        }
        card.child(row)
    }

    fn conversation(&self, seen: &Snapshot, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let talk = &seen.talk;
        let mut list = v_flex().id("assistant-talk").flex_1().min_h_0().overflow_y_scroll().track_scroll(&self.bottom).p_3().gap_2();
        if talk.messages.is_empty() && talk.streaming.is_empty() && !talk.running {
            let prompts = self.prompts.as_ref().map(Vec::as_slice).unwrap_or_default();
            let sentence = if talk.focus.is_none() { "Ask about the whole tree, or select a project." } else if prompts.is_empty() { "Ask about this project." } else { "Ask about this project, or pick a start:" };
            list = list.child(div().id("assistant-empty").test_support().aria_label(sentence).text_sm().text_color(theme.muted_foreground).child(sentence));
            for (ix, prompt) in prompts.iter().enumerate() {
                let text = prompt.text.clone();
                list = list.child(h_flex().child(Button::new(SharedString::from(format!("assistant-prompt-{ix}"))).outline().small().label(prompt.title.clone()).on_click(cx.listener(move |this, _, _, cx| {
                    this.talks().ask(&text);
                    cx.notify();
                }))));
            }
            if let Err(problem) = &self.prompts {
                let said = format!("The ready prompts could not be read: {problem}");
                list = list.child(div().id("assistant-prompts-problem").test_support().aria_label(said.clone()).text_xs().text_color(theme.warning).child(said));
            }
        }
        for (ix, message) in talk.messages.iter().enumerate() {
            let (who, mine) = match message.role {
                Role::User => ("you", true),
                Role::Assistant => ("assistant", false),
                Role::Notice => ("notice", false),
            };
            let under = [message.at.map(clock), message.status.clone().filter(|status| mine && !status.is_empty())].into_iter().flatten().collect::<Vec<_>>().join(" · ");
            let bubble = v_flex()
                .id(SharedString::from(format!("assistant-message-{ix}")))
                .test_support()
                .aria_label(format!("{who}: {}", message.text))
                .max_w(relative(0.92))
                .px_2()
                .py_1()
                .rounded_md()
                .when(mine, |bubble| bubble.bg(theme.accent))
                .when(message.role == Role::Notice, |bubble| bubble.text_color(theme.warning).text_sm())
                .child(if message.role == Role::Assistant { crate::markdown::view(SharedString::from(format!("answer-{ix}")), message.text.clone()).into_any_element() } else { div().child(message.text.clone()).into_any_element() })
                .when(!under.is_empty(), |bubble| bubble.child(div().text_xs().text_color(theme.muted_foreground).child(under)));
            list = list.child(h_flex().when(mine, |row| row.justify_end()).child(bubble));
        }
        if !talk.streaming.is_empty() {
            list = list.child(div().id("assistant-streaming").test_support().aria_label(talk.streaming.clone()).child(crate::markdown::view("answer-streaming", talk.streaming.clone())));
        }
        if talk.running {
            let doing = if talk.activity.is_empty() { "Writing the answer…".to_string() } else { talk.activity.clone() };
            list = list.child(h_flex().id("assistant-activity").test_support().aria_label(doing.clone()).gap_2().text_sm().text_color(theme.muted_foreground).child(Spinner::new().xsmall()).child(doing));
            if let TaskHealth::Quiet { seconds } = self.talks().health(talk) {
                let said = format!("Nothing came from the assistant for {}: it may be stuck.", TaskHealth::span(seconds));
                list = list.child(h_flex().gap_2().child(div().id("assistant-stuck").test_support().aria_label(said.clone()).text_sm().text_color(theme.muted_foreground).child(said)).child(Button::new("assistant-stuck-stop").small().label("Stop").on_click(cx.listener(|this, _, _, cx| {
                    this.talks().stop_answer();
                    cx.notify();
                }))));
            }
        }
        list.into_any_element()
    }

    fn log(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let entries: Vec<ActivityEntry> = self.talks().activity_log().into_iter().filter(|entry| self.show_cli || entry.kind != ActivityKind::Cli).collect();
        let tick = |id: &'static str, label: &'static str, on: bool, cx: &mut Context<Self>| {
            Button::new(id).ghost().small().label(format!("{} {label}", if on { "☑" } else { "☐" })).on_click(cx.listener(move |this, _, _, cx| {
                if id == "activity-cli" {
                    this.show_cli = !this.show_cli;
                    this.keep_flag(CLI_KEY, this.show_cli, cx);
                } else {
                    this.follow = !this.follow;
                    this.keep_flag(FOLLOW_KEY, this.follow, cx);
                }
                cx.notify();
            }))
        };
        let copied = entries.clone();
        let bar = h_flex()
            .gap_1()
            .px_2()
            .py_1()
            .border_b_1()
            .border_color(theme.border)
            .child(tick("activity-cli", "CLI commands", self.show_cli, cx))
            .child(tick("activity-follow", "Follow", self.follow, cx))
            .child(div().flex_1())
            .child(Button::new("activity-copy").ghost().small().label("Copy").disabled(entries.is_empty()).on_click(cx.listener(move |_, _, _, cx| cx.write_to_clipboard(ClipboardItem::new_string(ActivityEntry::text(&copied, &jiff::tz::TimeZone::system()))))))
            .child(Button::new("activity-clear").ghost().small().label("Clear").disabled(entries.is_empty()).on_click(cx.listener(|this, _, _, cx| {
                this.talks().clear_activity();
                this.opened.clear();
                cx.notify();
            })));
        if entries.is_empty() {
            return v_flex().flex_1().min_h_0().child(bar).child(v_flex().id("activity-none").test_support().aria_label("Nothing yet").flex_1().items_center().justify_center().gap_1().child(div().font_weight(FontWeight::SEMIBOLD).child("Nothing yet")).child(div().text_sm().text_color(theme.muted_foreground).child("Ask the assistant something: each step it takes is shown here."))).into_any_element();
        }
        let mut list = v_flex().id("activity-list").flex_1().min_h_0().overflow_y_scroll().track_scroll(&self.log_bottom).p_2().gap_1();
        for (ix, entry) in entries.iter().enumerate() {
            let open = self.opened.contains(&entry.id);
            let line = step(entry);
            let id = entry.id;
            let colour = if entry.ok == Some(false) {
                theme.danger
            } else {
                match entry.kind {
                    ActivityKind::Question => theme.primary,
                    ActivityKind::ApprovalAsked => theme.warning,
                    ActivityKind::ToolEnd | ActivityKind::RunEnd | ActivityKind::Approval => theme.success,
                    _ => theme.muted_foreground,
                }
            };
            let mut row = h_flex()
                .id(SharedString::from(format!("activity-{ix}")))
                .test_support()
                .aria_label(format!("{line}{}", entry.ms.map(|ms| format!(" · {}", duration(ms))).unwrap_or_default()))
                .items_start()
                .gap_2()
                .when(entry.kind == ActivityKind::Cli, |row| row.pl_5().text_xs())
                .child(div().flex_none().text_xs().text_color(theme.muted_foreground).child(clock(entry.at)))
                .child(crate::icons::icon(mark(entry)).flex_none().text_color(colour))
                .child(div().flex_1().min_w_0().text_sm().when(!open, |text| text.truncate()).child(line))
                .children(entry.ms.map(|ms| div().flex_none().text_xs().text_color(theme.muted_foreground).child(duration(ms))));
            if !entry.detail.is_empty() {
                // A double click on the row shows or hides its details, as its chevron does.
                row = row.on_click(cx.listener(move |this, event: &ClickEvent, _, cx| {
                    if event.click_count() == 2 {
                        if !this.opened.remove(&id) {
                            this.opened.insert(id);
                        }
                        cx.notify();
                    }
                }));
                row = row.child(Button::new(SharedString::from(format!("activity-toggle-{ix}"))).ghost().small().icon(if open { gpui_kit::assets::IconName::ChevronDown } else { gpui_kit::assets::IconName::ChevronRight }).on_click(cx.listener(move |this, _, _, cx| {
                    if !this.opened.remove(&id) {
                        this.opened.insert(id);
                    }
                    cx.notify();
                })));
            }
            list = list.child(row);
            if open {
                list = list.child(div().id(SharedString::from(format!("activity-detail-{ix}"))).test_support().aria_label(entry.detail.clone()).p_2().rounded_md().bg(theme.muted).text_xs().child(entry.detail.clone()));
            }
        }
        v_flex().flex_1().min_h_0().child(bar).child(list).into_any_element()
    }

    fn input_row(&self, seen: &Snapshot, cx: &mut Context<Self>) -> Div {
        let theme = cx.theme().clone();
        let prompts: Vec<PromptItem> = self.prompts.clone().unwrap_or_default();
        let collection = seen.talk.focus.as_ref().map(|focus| self.model.view().roots.iter().any(|root| root.id == focus.id));
        let field = self.input.clone();
        h_flex()
            .items_end()
            .gap_2()
            .p_2()
            .border_t_1()
            .border_color(theme.border)
            .child(Button::new("assistant-prompts").ghost().small().label("＋").dropdown_menu(move |menu, _, _| {
                let mut menu = prompts.iter().enumerate().fold(menu, |menu, (ix, prompt)| menu.menu(prompt.title.clone(), asks(format!("ask:{ix}"))));
                if !prompts.is_empty() {
                    menu = menu.separator();
                }
                if let Some(collection) = collection {
                    menu = menu.menu(if collection { "Prompts of This Project Collection…" } else { "Prompts of This Project…" }, asks("project-prompts"));
                }
                menu.menu("Prompts of the Application…", asks("settings"))
            }))
            .child(
                div()
                    .id("assistant-input")
                    .test_support()
                    .aria_label("Ask the assistant")
                    .flex_1()
                    .min_w_0()
                    .max_h(px(320.))
                    // ↑ on the first line and ↓ on the last are the earlier prompts'; elsewhere they move the cursor.
                    .capture_action(cx.listener(|this, _: &MoveUp, window, cx| {
                        if this.walk(true, window, cx) {
                            cx.stop_propagation();
                        }
                    }))
                    .capture_action(cx.listener(|this, _: &MoveDown, window, cx| {
                        if this.walk(false, window, cx) {
                            cx.stop_propagation();
                        }
                    }))
                    .on_click(move |_, window, cx| field.update(cx, |input, cx| input.focus(window, cx)))
                    .child(Textarea::new(&self.input)),
            )
            .child(if seen.talk.running {
                Button::new("assistant-stop").small().label("Stop").on_click(cx.listener(|this, _, _, cx| {
                    this.talks().stop_answer();
                    cx.notify();
                }))
            } else {
                Button::new("assistant-send").icon(gpui_kit::assets::IconName::Send).primary().small().label("Send").disabled(seen.draft.trim().is_empty()).on_click(cx.listener(|this, _, window, cx| this.send(window, cx)))
            })
    }
}

impl Render for AssistantPane {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let seen = self.talks().snapshot();
        self.sync_input(window, cx);
        self.load_prompts(&seen, cx);
        if self.detached && self.titled.is_empty() {
            self.titled = "WorkTrail Assistant".to_string();
            window.set_window_title(&self.titled);
        }
        let state = |title: &str, more: &str| v_flex().id("assistant-state").test_support().aria_label(title.to_string()).flex_1().items_center().justify_center().gap_2().p_4().child(div().font_weight(FontWeight::SEMIBOLD).child(title.to_string())).child(div().text_sm().text_color(theme.muted_foreground).child(more.to_string()));
        let body: AnyElement = match &seen.status {
            Status::Ready => {
                let middle = if self.activity { self.log(cx) } else { self.conversation(&seen, cx) };
                v_flex().flex_1().min_h_0().child(middle).children(seen.talk.confirmation.as_ref().map(|confirmation| self.approval(confirmation, cx))).child(self.input_row(&seen, cx)).into_any_element()
            }
            Status::Starting | Status::Stopped => state("Starting the assistant…", "").child(Spinner::new().small()).into_any_element(),
            Status::NeedsModel => state("Choose a model", seen.catalog_problem.as_deref().unwrap_or("The assistant needs a provider and a model: set its key and choose one.")).child(Button::new("assistant-settings").small().label("Open Settings…").on_click(|_, _, cx| crate::settings::open(cx))).into_any_element(),
            Status::Failed(problem) => state("The assistant is not running", problem)
                .child(Button::new("assistant-retry").small().label("Try Again").on_click(cx.listener(|this, _, _, cx| {
                    let talks = this.talks().clone();
                    cx.background_spawn(async move { talks.restart() }).detach();
                })))
                .into_any_element(),
        };
        let owner = self.owner.clone();
        v_flex()
            .id("assistant")
            .test_support()
            .aria_label(if self.detached { "The assistant in its own window" } else { "The assistant" })
            .track_focus(&self.keys)
            .when(self.detached, |pane| {
                pane.key_context("AssistantWindow")
                    .on_action(cx.listener(|this, _: &AssistantYes, _, cx| {
                        this.took_key(true, cx);
                    }))
                    .on_action(cx.listener(|this, _: &AssistantNo, _, cx| {
                        this.took_key(false, cx);
                    }))
                    .on_action(cx.listener(|this, asked: &AssistantDo, window, cx| this.act(&asked.what.clone(), window, cx)))
                    // A menu's command or a hot key asked here is the main window's to do.
                    .on_action(cx.listener({
                        let owner = owner.clone();
                        move |_, asked: &crate::keys::Operate, _, cx| owned::forward(&owner, Box::new(asked.clone()), cx)
                    }))
                    .on_action(cx.listener(move |_, asked: &crate::markdown::OpenLink, _, cx| owned::forward(&owner, Box::new(asked.clone()), cx)))
            })
            .size_full()
            .bg(theme.background)
            .text_color(theme.foreground)
            // With the keys in the input (where they are after a question was sent), Escape answers no to what the
            // assistant asks and ⌘Return yes. A plain Return stays the input's: a message being typed never
            // approves anything, a sending least of all.
            .capture_key_down(cx.listener(|this, event: &KeyDownEvent, _, cx| {
                let key = event.keystroke.key.as_str();
                let waiting = this.forgetting.is_some() || this.moving.is_some() || this.talks().snapshot().talk.confirmation.is_some();
                if !waiting {
                    return;
                }
                let yes = match key {
                    "escape" if !event.keystroke.modifiers.modified() => false,
                    "enter" if event.keystroke.modifiers.platform => true,
                    _ => return,
                };
                if this.took_key(yes, cx) {
                    cx.stop_propagation();
                }
            }))
            .child(self.header(&seen, cx))
            .children(self.asked(&seen, cx))
            .child(body)
    }
}
