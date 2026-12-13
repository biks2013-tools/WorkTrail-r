//! The Add Emails window: the mailbox is searched, what is found is listed by conversation, the email last chosen is
//! read from the mailbox and shown beside the list, and the chosen ones are saved into the node (or another one).
//! It belongs to a main window, whose model does the work. The mailbox is only read: emails are copied.

use crate::owned;
use crate::shell::when;
use gpui_kit::base::Root;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::spinner::Spinner;
use gpui_kit::component::menu::DropdownMenu as _;
use gpui_kit::component::{ActiveTheme as _, Disableable as _, Sizable as _, h_flex, h_resizable, resizable_panel, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use worktrail_view::desk::Desk;
use worktrail_view::explorer::all_nodes;
use worktrail_view::format::{self, FormatLocale};
use worktrail_view::markup::EmailBody;
use worktrail_view::models::*;
use worktrail_view::threads::MailboxThreads;
use worktrail_view::worker::Worker;
use worktrail_view::workspace::{MAILBOX_SEARCH_SIZE, Open, Workspace};

pub const KIND: &str = "add-email";

actions!(worktrail, [AddChosen, CloseAdd]);

/// Saves the chosen emails into another node, by its id.
#[derive(Clone, PartialEq, Debug, Action)]
#[action(namespace = worktrail, no_json)]
pub struct AddElsewhere {
    pub node: SharedString,
}

type Then = Box<dyn FnOnce(&mut AddEmails, &mut Context<AddEmails>) + Send>;

pub struct AddEmails {
    desk: Arc<Desk>,
    owner: String,
    model: Arc<Workspace>,
    target: TreeItem,
    window: AnyWindowHandle,
    query: Entity<InputState>,
    note: Entity<InputState>,
    keys: FocusHandle,
    results: Vec<MailboxMessage>,
    searching: bool,
    searched: bool,
    problem: Option<String>,
    selected: Vec<String>,
    /// The email shown on the right: the one last added to the selection.
    focus: Option<String>,
    peeks: HashMap<String, Result<MailboxPeek, String>>,
    reading: HashSet<String>,
    show_quoted: bool,
    thread: bool,
    attachments: bool,
    adding: bool,
    /// While adding: how many of how many calls are done.
    progress: Arc<Mutex<Option<(usize, usize)>>>,
    /// Emails of this search that were saved into another node: message id → that node's path.
    filed: HashMap<String, String>,
    worker: Arc<Worker>,
    after: Arc<Mutex<Vec<Then>>>,
    dirty: Arc<AtomicBool>,
    titled: String,
    _held: Vec<Subscription>,
    _poll: Task<()>,
}

/// The Add Emails windows that are open, by the main window they belong to.
#[derive(Default)]
struct Opened(HashMap<String, (WindowHandle<Root>, Entity<AddEmails>)>);

impl Global for Opened {}

/// The window of a main window, when it is open.
pub fn of(owner: &str, cx: &App) -> Option<(WindowHandle<Root>, Entity<AddEmails>)> {
    // Only while the window is there: the entry outlives a window closed with its main window.
    owned::owned(owner, KIND, cx)?;
    cx.try_global::<Opened>()?.0.get(owner).cloned()
}

/// Opens the window for the node, or brings it to the front on that node when the main window has one open.
pub fn open(desk: Arc<Desk>, owner: String, target: TreeItem, cx: &mut App) {
    if let Some((window, view)) = of(&owner, cx) {
        let onto = target.clone();
        if window.update(cx, |_, window, cx| {
            view.update(cx, |view, cx| view.aim(onto, cx));
            window.activate_window();
        }).is_ok() {
            return;
        }
    }
    let store = cx.global::<crate::keys::Keys>().store.clone();
    let bounds = owned::opening(owned::ADD_EMAIL, &store, None, size(px(1040.), px(700.)), cx);
    let options = WindowOptions { window_bounds: Some(WindowBounds::Windowed(bounds)), window_min_size: Some(size(px(760.), px(480.))), titlebar: Some(TitlebarOptions { title: Some(format!("Add Emails to “{}”", target.title).into()), ..Default::default() }), ..Default::default() };
    let opened = cx.open_window(options, move |window, cx| {
        let view = cx.new(|cx| AddEmails::new(desk, &owner, target, window, cx));
        cx.new(|cx| Root::new(view, window, cx))
    });
    cx.spawn(async move |_| {
        if let Err(error) = opened.await {
            eprintln!("worktrail-app: the Add Emails window: {error}");
        }
    })
    .detach();
}

fn forget(owner: &str, cx: &mut App) {
    owned::owned_gone(owner, KIND, cx);
    cx.default_global::<Opened>().0.remove(owner);
}

impl AddEmails {
    pub fn new(desk: Arc<Desk>, owner: &str, target: TreeItem, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let model = desk.model(owner);
        let query = cx.new(|cx| InputState::new(window, cx).placeholder("Words, from:anna, subject:budget, has:attachment…"));
        let note = cx.new(|cx| InputState::new(window, cx).placeholder("Why it matters (optional)"));
        let keys = cx.focus_handle();
        let dirty = Arc::new(AtomicBool::new(false));
        let handle = window.window_handle();
        owned::owned_appeared(owner, KIND, handle, cx);
        let held = vec![
            cx.subscribe_in(&query, window, |this: &mut AddEmails, _, event: &InputEvent, _, cx| {
                if matches!(event, InputEvent::PressEnter { .. }) {
                    this.search(cx);
                }
            }),
            cx.subscribe_in(&note, window, |this: &mut AddEmails, _, event: &InputEvent, _, cx| {
                if matches!(event, InputEvent::PressEnter { .. }) {
                    this.add(None, cx);
                }
            }),
            cx.observe_window_bounds(window, |_, window, cx| {
                let store = cx.global::<crate::keys::Keys>().store.clone();
                owned::keep(owned::ADD_EMAIL, &store, window, cx);
            }),
        ];
        // Closed by its own button: it is no longer the main window's.
        let gone = owner.to_string();
        window.on_window_should_close(cx, move |_, cx| {
            forget(&gone, cx);
            true
        });
        let flag = dirty.clone();
        let poll = cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(Duration::from_millis(30)).await;
                let news = flag.swap(false, Ordering::SeqCst);
                if this.update(cx, |this, cx| this.tick(news, cx)).is_err() {
                    break;
                }
            }
        });
        let view = cx.entity();
        if let Some(window) = handle.downcast::<Root>() {
            cx.default_global::<Opened>().0.insert(owner.to_string(), (window, view));
        }
        query.update(cx, |field, cx| field.focus(window, cx));
        AddEmails { desk, owner: owner.to_string(), model, target, window: handle, query, note, keys, results: Vec::new(), searching: false, searched: false, problem: None, selected: Vec::new(), focus: None, peeks: HashMap::new(), reading: HashSet::new(), show_quoted: false, thread: false, attachments: true, adding: false, progress: Arc::default(), filed: HashMap::new(), worker: Arc::new(Worker::new(&format!("{owner}-add-email"))), after: Arc::default(), dirty, titled: String::new(), _held: held, _poll: poll }
    }

    /// The window is asked for another node: what was found for the first one is not this one's.
    fn aim(&mut self, target: TreeItem, cx: &mut Context<Self>) {
        if target.id != self.target.id {
            self.target = target;
            (self.results, self.selected, self.focus, self.searched, self.problem) = (Vec::new(), Vec::new(), None, false, None);
            self.filed.clear();
        }
        cx.notify();
    }

    pub fn target(&self) -> &TreeItem {
        &self.target
    }

    pub fn selected(&self) -> &[String] {
        &self.selected
    }

    /// Takes what the work left. A window whose main window is gone closes itself at once.
    fn tick(&mut self, news: bool, cx: &mut Context<Self>) {
        if !self.desk.open().contains(&self.owner) {
            return self.close(cx);
        }
        if news || self.adding {
            self.take(cx);
        }
    }

    fn take(&mut self, cx: &mut Context<Self>) {
        let waiting: Vec<Then> = std::mem::take(&mut *self.after.lock().unwrap_or_else(|poisoned| poisoned.into_inner()));
        for then in waiting {
            then(self, cx);
        }
        cx.notify();
    }

    /// Waits for the window's work to end and takes what it left: for a test, which has no clock to wait on.
    pub fn settle(&mut self, cx: &mut Context<Self>) {
        self.worker.idle();
        self.dirty.store(false, Ordering::SeqCst);
        if !self.desk.open().contains(&self.owner) {
            return self.close(cx);
        }
        self.take(cx);
    }

    fn later(&self, work: impl FnOnce(&Arc<Workspace>) -> Then + Send + 'static) {
        let (model, after, dirty) = (self.model.clone(), self.after.clone(), self.dirty.clone());
        self.worker.run(move || {
            let then = work(&model);
            after.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).push(then);
            dirty.store(true, Ordering::SeqCst);
        });
    }

    fn close(&mut self, cx: &mut Context<Self>) {
        let window = self.window;
        forget(&self.owner, cx);
        cx.defer(move |cx| {
            let _ = window.update(cx, |_, window, _| window.remove_window());
        });
    }

    fn search(&mut self, cx: &mut Context<Self>) {
        let text = self.query.read(cx).value().trim().to_string();
        if text.is_empty() || self.searching {
            return;
        }
        (self.searching, self.problem, self.selected, self.focus) = (true, None, Vec::new(), None);
        self.filed.clear();
        let target = self.target.clone();
        self.later(move |model| {
            let found = model.search_mailbox(&text, &target);
            Box::new(move |this, _| {
                (this.searching, this.searched) = (false, true);
                match found {
                    Ok(found) => this.results = found,
                    Err(problem) => (this.results, this.problem) = (Vec::new(), Some(problem.message)),
                }
            })
        });
        cx.notify();
    }

    /// The selection changed: the email last added to it is the one read; when that one left, another of them.
    fn choose(&mut self, next: Vec<String>, cx: &mut Context<Self>) {
        if let Some(added) = next.iter().find(|id| !self.selected.contains(id)) {
            self.focus = Some(added.clone());
            self.show_quoted = false;
        } else if self.focus.as_ref().is_some_and(|focus| !next.contains(focus)) {
            self.focus = next.first().cloned();
            self.show_quoted = false;
        }
        self.selected = next;
        if let Some(id) = self.focus.clone()
            && !self.peeks.contains_key(&id)
            && self.reading.insert(id.clone())
        {
            self.later(move |model| {
                let peek = model.peek_mailbox(&id).map_err(|problem| problem.message);
                Box::new(move |this, _| {
                    this.reading.remove(&id);
                    this.peeks.insert(id, peek);
                })
            });
        }
        cx.notify();
    }

    /// The ids to add: with the whole conversation, one email per conversation is enough.
    fn to_add(&self) -> Vec<String> {
        let chosen = self.results.iter().filter(|message| self.selected.contains(&message.id));
        if !self.thread {
            return chosen.map(|message| message.id.clone()).collect();
        }
        let mut conversations = HashSet::new();
        chosen.filter(|message| message.conversation_id.as_ref().is_none_or(|conversation| conversations.insert(conversation.clone()))).map(|message| message.id.clone()).collect()
    }

    /// Saves the chosen emails: into the window's node (the window closes when it is done), or into another one
    /// (the window stays, and the rows say where they went).
    fn add(&mut self, elsewhere: Option<TreeItem>, cx: &mut Context<Self>) {
        if self.selected.is_empty() || self.adding {
            return;
        }
        let ids = self.to_add();
        // With the whole conversation, every listed email of those conversations went along.
        let conversations: HashSet<&String> = self.results.iter().filter(|message| self.selected.contains(&message.id)).filter_map(|message| message.conversation_id.as_ref()).collect();
        let covered: Vec<String> = if self.thread { self.results.iter().filter(|message| self.selected.contains(&message.id) || message.conversation_id.as_ref().is_some_and(|conversation| conversations.contains(conversation))).map(|message| message.id.clone()).collect() } else { self.selected.clone() };
        let target = elsewhere.clone().unwrap_or_else(|| self.target.clone());
        let (thread, attachments, note) = (self.thread, self.attachments, self.note.read(cx).value().trim().to_string());
        let progress = self.progress.clone();
        *progress.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = Some((0, ids.len()));
        self.adding = true;
        self.later(move |model| {
            let total = ids.len();
            let done = model.add_emails(&ids, &target, thread, attachments, &note, &|count| *progress.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = Some((count, total)));
            Box::new(move |this, cx| {
                this.adding = false;
                *this.progress.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = None;
                if !done {
                    return;
                }
                if elsewhere.is_some() {
                    for id in covered {
                        this.peeks.remove(&id);
                        this.filed.insert(id, target.path.clone());
                    }
                    (this.selected, this.focus) = (Vec::new(), None);
                } else {
                    this.close(cx);
                }
            })
        });
        cx.notify();
    }

    fn found(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let state = |title: &str, more: &str| v_flex().id("found-state").test_support().aria_label(title.to_string()).size_full().items_center().justify_center().gap_1().p_4().child(div().font_weight(FontWeight::SEMIBOLD).child(title.to_string())).child(div().text_sm().text_color(theme.muted_foreground).child(more.to_string())).into_any_element();
        if self.searching {
            return v_flex().size_full().items_center().justify_center().child(Spinner::new().small()).child(state("Searching the mailbox…", "")).into_any_element();
        }
        if let Some(problem) = &self.problem {
            return state("The search failed", problem);
        }
        if self.results.is_empty() {
            return state(if self.searched { "Nothing found" } else { "Search your work mailbox" }, "The search uses the same words as the search box of M365Mail. Emails of the same conversation are listed together; the emails already saved in this node are left out.");
        }
        let mut list = v_flex().id("found-list").flex_1().min_h_0().overflow_y_scroll();
        if self.results.len() >= MAILBOX_SEARCH_SIZE {
            let said = format!("Only the newest {} emails. To look further back, add before:yyyy-mm-dd to the search.", self.results.len());
            list = list.child(div().id("found-limit").test_support().aria_label(said.clone()).px_3().py_1().text_xs().text_color(theme.muted_foreground).child(said));
        }
        let mut at = 0usize;
        for (t, conversation) in MailboxThreads::group(&self.results).iter().enumerate() {
            let many = conversation.messages.len() > 1;
            if many {
                let ids: Vec<String> = conversation.messages.iter().map(|message| message.id.clone()).collect();
                let all = ids.iter().all(|id| self.selected.contains(id));
                let subject = if conversation.subject.is_empty() { "(no subject)".to_string() } else { conversation.subject.clone() };
                list = list.child(
                    h_flex()
                        .id(SharedString::from(format!("found-thread-{t}")))
                        .test_support()
                        .aria_label(format!("{subject} · {}", ids.len()))
                        .gap_2()
                        .px_3()
                        .py_1()
                        .bg(theme.muted)
                        .text_xs()
                        .child(div().flex_1().min_w_0().truncate().child(subject))
                        .child(div().text_color(theme.muted_foreground).child(ids.len().to_string()))
                        .child(Button::new(SharedString::from(format!("found-thread-{t}-all"))).ghost().small().label(if all { "Deselect" } else { "Select All" }).on_click(cx.listener(move |this, _, _, cx| {
                            let mut next: Vec<String> = this.selected.iter().filter(|id| !ids.contains(id)).cloned().collect();
                            if !all {
                                next.extend(ids.iter().cloned());
                            }
                            this.choose(next, cx);
                        }))),
                );
            }
            for message in &conversation.messages {
                let on = self.selected.contains(&message.id);
                let id = message.id.clone();
                let filed = self.filed.get(&message.id).map(|path| format!("Saved in {path}"));
                let from = message.from.as_ref().map(Person::display).unwrap_or_default();
                let said = format!("{from} · {} · {}{}", message.subject, if on { "selected" } else { "not selected" }, filed.as_ref().map(|filed| format!(" · {filed}")).unwrap_or_default());
                list = list.child(
                    v_flex()
                        .id(SharedString::from(format!("found-{at}")))
                        .test_support()
                        .aria_label(said)
                        .px_3()
                        .py_1()
                        .when(many, |row| row.pl_6())
                        .border_b_1()
                        .border_color(theme.border)
                        .cursor_pointer()
                        .when(on, |row| row.bg(theme.accent))
                        .child(h_flex().gap_2().child(div().flex_1().min_w_0().truncate().font_weight(FontWeight::MEDIUM).child(format!("{from}{}", if message.has_attachments { " · 📎" } else { "" }))).child(div().text_xs().text_color(theme.muted_foreground).child(when(message.received.as_deref()))))
                        .child(div().truncate().child(message.subject.clone()))
                        .child(div().truncate().text_xs().text_color(theme.muted_foreground).child(message.preview.clone()))
                        .children(filed.map(|filed| div().truncate().text_xs().text_color(theme.success).child(format!("✓ {filed}"))))
                        .on_click(cx.listener(move |this, event: &ClickEvent, window, cx| {
                            // A click chooses the one email; with ⌘ it joins or leaves the others.
                            let next = if event.modifiers().platform {
                                match this.selected.iter().position(|one| one == &id) {
                                    Some(at) => this.selected.iter().enumerate().filter(|(ix, _)| *ix != at).map(|(_, one)| one.clone()).collect(),
                                    None => this.selected.iter().cloned().chain([id.clone()]).collect(),
                                }
                            } else {
                                vec![id.clone()]
                            };
                            window.focus(&this.keys, cx);
                            this.choose(next, cx);
                        })),
                );
                at += 1;
            }
        }
        list.into_any_element()
    }

    fn details(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let state = |title: &str, more: &str| v_flex().id("peek-state").test_support().aria_label(title.to_string()).size_full().items_center().justify_center().gap_1().p_4().child(div().font_weight(FontWeight::SEMIBOLD).child(title.to_string())).child(div().text_sm().text_color(theme.muted_foreground).child(more.to_string())).into_any_element();
        let Some(focus) = &self.focus else { return state("Select an email", "Its recipients, attachments and text show here.") };
        let peek = match self.peeks.get(focus) {
            Some(Ok(peek)) => peek,
            Some(Err(problem)) => return state("The email could not be read", problem),
            None => return state("Reading the email…", ""),
        };
        let folder = self.results.iter().find(|message| &message.id == focus).and_then(|message| message.folder.clone()).filter(|folder| !folder.is_empty());
        let people = |all: &[Person]| all.iter().map(Person::display).collect::<Vec<_>>().join(", ");
        let mut fields = vec![("From", peek.from.as_ref().map(Person::display).unwrap_or_default()), ("To", people(&peek.to))];
        if !peek.cc.is_empty() {
            fields.push(("Cc", people(&peek.cc)));
        }
        fields.push(("Sent", when(peek.sent.as_deref().or(peek.received.as_deref()))));
        if let Some(folder) = folder {
            fields.push(("Folder", folder));
        }
        let said = fields.iter().map(|(name, value)| format!("{name} {value}")).collect::<Vec<_>>().join(" · ");
        let segments = EmailBody::segments(&peek.text);
        let quoted: Vec<_> = segments.iter().filter(|segment| segment.level > 0).collect();
        let mut body = v_flex().id("peek").size_full().overflow_y_scroll().p_4().gap_3().child(div().id("peek-subject").test_support().aria_label(peek.subject.clone()).text_lg().font_weight(FontWeight::SEMIBOLD).child(peek.subject.clone()));
        if !peek.saved_in.is_empty() {
            let saved = format!("Already saved in {}", peek.saved_in.iter().map(|holder| holder.path.clone()).collect::<Vec<_>>().join(", "));
            body = body.child(div().id("peek-saved").test_support().aria_label(saved.clone()).text_sm().text_color(theme.success).child(format!("✓ {saved}")));
        }
        body = body.child(v_flex().id("peek-fields").test_support().aria_label(said).gap_1().text_sm().children(fields.into_iter().map(|(name, value)| h_flex().items_start().gap_2().child(div().w(px(52.)).flex_none().text_color(theme.muted_foreground).child(name)).child(div().flex_1().min_w_0().child(value)))));
        if !peek.attachments.is_empty() {
            body = body.child(v_flex().gap_1().text_sm().children(peek.attachments.iter().enumerate().map(|(ix, attachment)| {
                let said = format!("{}  {}", attachment.name, format::size(attachment.size, FormatLocale::EnGb));
                div().id(("peek-attachment", ix)).test_support().aria_label(said.clone()).child(format!("📎 {said}"))
            })));
        }
        if let Some(link) = peek.web_link.clone() {
            body = body.child(h_flex().child(Button::new("peek-outlook").link().small().label("Open in Outlook").on_click(cx.listener(move |this, _, _, cx| {
                // Only what `Workspace::open_link` gives: an address of the web or of mail.
                if let Some(Open::Link(link)) = this.model.open_link(Some(&link)) {
                    cx.open_url(&link);
                }
            }))));
        }
        body = body.child(div().h(px(1.)).bg(theme.border));
        let own = segments.iter().filter(|segment| segment.level == 0).map(|segment| segment.text.clone()).collect::<Vec<_>>().join("\n\n");
        body = body.child(div().id("peek-text").test_support().aria_label(own.clone()).child(own));
        if !quoted.is_empty() {
            let shown = self.show_quoted;
            body = body.child(h_flex().child(Button::new("peek-quoted").link().small().label(if shown { "Hide the earlier messages it quotes" } else { "Show the earlier messages it quotes" }).on_click(cx.listener(|this, _, _, cx| {
                this.show_quoted = !this.show_quoted;
                cx.notify();
            }))));
            if shown {
                body = body.children(quoted.iter().enumerate().map(|(ix, segment)| div().id(("peek-quote", ix)).test_support().aria_label(segment.text.clone()).pl(px(segment.level as f32 * 14.)).text_color(theme.muted_foreground).child(segment.text.clone())));
            }
        }
        body.into_any_element()
    }

    fn footer(&self, cx: &mut Context<Self>) -> Div {
        let theme = cx.theme().clone();
        let tick = |id: &'static str, label: &'static str, on: bool, cx: &mut Context<Self>| {
            Button::new(id).ghost().small().label(format!("{} {label}", if on { "☑" } else { "☐" })).on_click(cx.listener(move |this, _, _, cx| {
                match id {
                    "add-thread" => this.thread = !this.thread,
                    _ => this.attachments = !this.attachments,
                }
                cx.notify();
            }))
        };
        let progress = *self.progress.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        let idle = self.selected.is_empty() || self.adding;
        let elsewhere: Vec<TreeItem> = all_nodes(&self.model.view().roots).into_iter().filter(|node| node.id != self.target.id && !node.is_hidden()).collect();
        h_flex()
            .gap_3()
            .p_3()
            .border_t_1()
            .border_color(theme.border)
            .child(tick("add-thread", "The whole conversation", self.thread, cx))
            .child(tick("add-attachments", "With attachments", self.attachments, cx))
            .child(div().flex_1().min_w(px(160.)).child(Input::new(&self.note).id("add-note").small()))
            .children(match (self.adding, progress) {
                (true, Some((done, total))) => {
                    let said = format!("{} {} of {total}…", if self.thread { "Conversation" } else { "Email" }, (done + 1).min(total));
                    Some(div().id("add-progress").test_support().aria_label(said.clone()).text_sm().text_color(theme.muted_foreground).child(said))
                }
                _ => None,
            })
            .child(Button::new("add-elsewhere").ghost().small().label("Add to Another Node").disabled(idle).dropdown_menu(move |menu, _, _| elsewhere.iter().fold(menu, |menu, node| menu.menu(node.path.clone(), Box::new(AddElsewhere { node: node.id.clone().into() })))))
            .child(Button::new("add-cancel").ghost().small().label(if self.filed.is_empty() { "Cancel" } else { "Done" }).on_click(cx.listener(|this, _, _, cx| this.close(cx))))
            .child(Button::new("add-yes").primary().small().label(if self.selected.len() > 1 { format!("Add {} Emails", self.selected.len()) } else { "Add Email".to_string() }).disabled(idle).on_click(cx.listener(|this, _, _, cx| this.add(None, cx))))
    }
}

impl Render for AddEmails {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let named = format!("Add Emails to “{}”", self.target.title);
        if named != self.titled {
            window.set_window_title(&named);
            self.titled = named.clone();
        }
        let owner = self.owner.clone();
        let asked = self.query.read(cx).value().trim().is_empty() || self.searching;
        v_flex()
            .id("add-emails")
            .test_support()
            .aria_label(named)
            .key_context("AddEmails")
            .track_focus(&self.keys)
            .size_full()
            .bg(theme.background)
            .text_color(theme.foreground)
            .on_action(cx.listener(|this, _: &AddChosen, _, cx| this.add(None, cx)))
            .on_action(cx.listener(|this, _: &CloseAdd, _, cx| this.close(cx)))
            .on_action(cx.listener(|this, asked: &AddElsewhere, _, cx| {
                let node = all_nodes(&this.model.view().roots).into_iter().find(|node| node.id == asked.node.as_ref());
                if node.is_some() {
                    this.add(node, cx);
                }
            }))
            // A menu's command or a hot key asked here is the main window's to do.
            .on_action(cx.listener(move |_, asked: &crate::keys::Operate, _, cx| owned::forward(&owner, Box::new(asked.clone()), cx)))
            .child(h_flex().gap_2().p_3().border_b_1().border_color(theme.border).child(div().flex_1().child(Input::new(&self.query).id("add-search").small())).child(Button::new("add-search-go").small().label("Search").disabled(asked).on_click(cx.listener(|this, _, _, cx| this.search(cx)))))
            .child({
                // The list's width is kept (`split.add-email`); the list is not closed here.
                let split = worktrail_view::split_memory::SplitPanes::new("split.add-email", 420., 300., 320., false);
                let width = split.width(&cx.global::<crate::keys::Keys>().store());
                div().flex_1().min_h_0().size_full().child(
                    h_resizable("add-email-split")
                        .child(resizable_panel().size(px(width as f32)).size_range(px(300.)..px(900.)).child(v_flex().id("found").size_full().child(self.found(cx))))
                        .child(resizable_panel().size_range(px(320.)..px(4000.)).child(div().size_full().child(self.details(cx))))
                        .on_resize(move |state, _, cx| {
                            if let Some(width) = state.read(cx).sizes().first() {
                                let _ = split.save_width(&cx.global::<crate::keys::Keys>().store(), f64::from(f32::from(*width)));
                            }
                        }),
                )
            })
            .child(self.footer(cx))
    }
}
