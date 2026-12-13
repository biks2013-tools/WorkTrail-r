//! The editor of the user's prompts for the assistant at one level: the application's (Settings ▸ Prompts) or a
//! node's. In place of upstream's app/Sources/worktree-app/PromptsView.swift (`PromptsEditor`, `PromptEditSheet`).
//! It reads and changes them only through the tool (`prompt list / add / update / remove / on / off`, by the
//! settings model of the desk); the form and the question about removing stand in the page and answer to the
//! keyboard: Return in a one-line field and ⌘Return save, Return removes, Escape gives up.

use gpui_kit::component::button::*;
use gpui_kit::component::input::InputEvent;
use gpui_kit::component::input::*;
use gpui_kit::component::{ActiveTheme as _, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use std::sync::Arc;
use worktrail_view::commands::Error;
use worktrail_view::desk::Desk;
use worktrail_view::models::{PromptItem, PromptList, TreeItem};

/// A prompt being written: a new one, or a change of `original`.
struct Edit {
    original: Option<PromptItem>,
    title: Entity<InputState>,
    name: Entity<InputState>,
    text: Entity<TextareaState>,
    in_collections: bool,
    in_projects: bool,
    problem: Option<String>,
}

/// What started a command: what it refuses is said there, and only that closes when it is done.
#[derive(Clone, Copy, PartialEq)]
enum From {
    Page,
    Form,
    Question,
}

pub struct PromptsEditor {
    desk: Arc<Desk>,
    /// The node whose level this is; none: the application's.
    node: Option<TreeItem>,
    list: Option<PromptList>,
    problem: Option<String>,
    editing: Option<Edit>,
    removing: Option<PromptItem>,
    /// A change is on its way: another is not started until it answered.
    busy: bool,
    focus: FocusHandle,
    _heard: Vec<Subscription>,
}

impl PromptsEditor {
    pub fn new(desk: Arc<Desk>, node: Option<TreeItem>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let mut this = PromptsEditor { desk, node, list: None, problem: None, editing: None, removing: None, busy: false, focus: cx.focus_handle(), _heard: Vec::new() };
        this.run("list", Vec::new(), None, From::Page, window, cx);
        this
    }

    /// The text of the form's several lines, for a test (the field takes no id of its own).
    pub fn form_text(&self, cx: &App) -> Option<String> {
        self.editing.as_ref().map(|edit| edit.text.read(cx).value().to_string())
    }

    /// A project collection's level and the application's say where a prompt is shown; a project's are its own.
    fn chooses(&self) -> bool {
        self.list.as_ref().is_none_or(|list| list.level != "project")
    }

    fn level_name(&self) -> String {
        match &self.list {
            Some(list) if list.level != "app" => format!("“{}”", list.title.clone().or_else(|| list.path.clone()).unwrap_or_default()),
            _ => "the application".to_string(),
        }
    }

    /// Gives the editor the keys: a sheet that holds it has no field of its own to take them.
    pub fn keys(&self) -> FocusHandle {
        self.focus.clone()
    }

    /// Reads the prompts again (the page is shown again: another window may have changed them).
    pub fn reload(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.run("list", Vec::new(), None, From::Page, window, cx);
    }

    /// Runs `prompt <command>` at this level, away from the window's thread. What it refuses is said where it was
    /// started (the form, else the page); when it is done only what started it closes.
    fn run(&mut self, command: &'static str, arguments: Vec<String>, input: Option<String>, from: From, window: &mut Window, cx: &mut Context<Self>) {
        if command != "list" {
            if self.busy {
                return;
            }
            self.busy = true;
        }
        let (desk, node) = (self.desk.clone(), self.node.clone());
        let done = cx.background_spawn(async move {
            let model = desk.settings();
            if command == "list" { model.prompts(node.as_ref()) } else { model.change_prompts(command, node.as_ref(), &arguments, input.as_deref()) }
        });
        cx.spawn_in(window, async move |this, cx| {
            let answer: Result<PromptList, Error> = done.await;
            let _ = this.update_in(cx, |this, window, cx| {
                if command != "list" {
                    this.busy = false;
                }
                match answer {
                    Ok(list) => {
                        this.list = Some(list);
                        this.problem = None;
                        match from {
                            From::Form => this.editing = None,
                            From::Question => this.removing = None,
                            From::Page => {}
                        }
                        // A question about a prompt that is no longer this level's own has nothing to ask.
                        if this.removing.as_ref().is_some_and(|asked| !this.list.as_ref().is_some_and(|list| list.prompts.iter().any(|prompt| prompt.own && prompt.name == asked.name))) {
                            this.removing = None;
                        }
                        if from != From::Page {
                            window.focus(&this.focus, cx);
                        }
                    }
                    Err(error) => match (from, &mut this.editing) {
                        (From::Form, Some(edit)) => edit.problem = Some(error.message),
                        _ => {
                            if from == From::Question {
                                this.removing = None;
                            }
                            this.problem = Some(error.message);
                        }
                    },
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn edit(&mut self, original: Option<PromptItem>, window: &mut Window, cx: &mut Context<Self>) {
        let of = |pick: fn(&PromptItem) -> &String| original.as_ref().map(|prompt| pick(prompt).clone()).unwrap_or_default();
        let title = cx.new(|cx| InputState::new(window, cx).placeholder("Title: what the button says").default_value(of(|prompt| &prompt.title)));
        let name = cx.new(|cx| InputState::new(window, cx).placeholder("Name: one word, such as weekly-summary").default_value(of(|prompt| &prompt.name)));
        let text = cx.new(|cx| TextareaState::new(window, cx).auto_grow(4, 14).placeholder("What the assistant is asked").default_value(of(|prompt| &prompt.text)));
        self._heard = [&title, &name]
            .into_iter()
            .map(|field| {
                cx.subscribe_in(field, window, |this: &mut PromptsEditor, _, event: &InputEvent, window, cx| {
                    if matches!(event, InputEvent::PressEnter { secondary: false, .. }) {
                        this.save(window, cx);
                    }
                })
            })
            .collect();
        title.update(cx, |input, cx| input.focus(window, cx));
        self.editing = Some(Edit {
            in_collections: original.as_ref().is_none_or(PromptItem::shows_in_collections),
            in_projects: original.as_ref().is_none_or(PromptItem::shows_in_projects),
            original,
            title,
            name,
            text,
            problem: None,
        });
        self.removing = None;
        cx.notify();
    }

    fn save(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let chooses = self.chooses();
        let Some(edit) = &mut self.editing else { return };
        let read = |field: &Entity<InputState>| field.read(cx).value().trim().to_string();
        let (title, name, text) = (read(&edit.title), read(&edit.name), edit.text.read(cx).value().trim().to_string());
        if title.is_empty() || name.is_empty() || text.is_empty() {
            edit.problem = Some("A prompt needs a title, a name and a text.".to_string());
            cx.notify();
            return;
        }
        let show = match (edit.in_collections, edit.in_projects) {
            (true, true) => "both",
            (true, false) => "collection",
            (false, true) => "project",
            (false, false) => "none",
        };
        let places = if chooses { vec!["--show".to_string(), show.to_string()] } else { Vec::new() };
        // The text goes to the command on its input: it can have several lines and start with anything.
        let (command, mut arguments) = match &edit.original {
            Some(original) => ("update", vec![original.name.clone(), "--name".to_string(), name, "--title".to_string(), title, "--body".to_string(), "-".to_string()]),
            None => ("add", vec![name, title, "-".to_string()]),
        };
        arguments.extend(places);
        self.run(command, arguments, Some(text), From::Form, window, cx);
    }

    /// Return reached the window that holds this editor in a sheet: whether it was the editor's (its question
    /// about removing is answered; a field of its form saves by itself), so that the sheet does not close on it.
    pub fn took_return(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if let Some(asked) = &self.removing {
            let name = asked.name.clone();
            self.run("remove", vec![name], None, From::Question, window, cx);
            return true;
        }
        self.editing.is_some()
    }

    /// Escape likewise: it gives up the form or the question, when there is one.
    pub fn took_escape(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let open = self.editing.is_some() || self.removing.is_some();
        if open {
            self.cancel(window, cx);
        }
        open
    }

    fn cancel(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.editing = None;
        self.removing = None;
        window.focus(&self.focus, cx);
        cx.notify();
    }

    fn pressed(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let keys = &event.keystroke;
        let plain = !keys.modifiers.modified();
        if self.removing.is_some() && plain && keys.key == "enter" {
            let name = self.removing.as_ref().map(|prompt| prompt.name.clone()).unwrap_or_default();
            self.run("remove", vec![name], None, From::Question, window, cx);
        } else if self.editing.is_some() && keys.key == "enter" && keys.modifiers.platform {
            self.save(window, cx);
        } else if (self.editing.is_some() || self.removing.is_some()) && plain && keys.key == "escape" {
            self.cancel(window, cx);
        } else {
            return;
        }
        cx.stop_propagation();
    }

    /// For a prompt of the application or of a project collection: the lists it is shown in.
    fn places(prompt: &PromptItem) -> Option<&'static str> {
        prompt.show.as_ref()?;
        Some(match (prompt.shows_in_collections(), prompt.shows_in_projects()) {
            (true, true) => "in project collections and projects",
            (true, false) => "in project collections only",
            (false, true) => "in projects only",
            (false, false) => "shown nowhere",
        })
    }

    fn row(&self, prompt: &PromptItem, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let name = prompt.name.clone();
        let here = self.list.as_ref().is_some_and(|list| list.off.contains(&prompt.name));
        let source = if !prompt.own {
            Some(if prompt.scope.as_deref() == Some("tree") { format!("{} · whole tree", prompt.source()) } else { prompt.source() })
        } else {
            Self::places(prompt).map(str::to_string)
        };
        let state = if prompt.own {
            source.clone().unwrap_or_else(|| "own".to_string())
        } else if prompt.replaced {
            "replaced".to_string()
        } else if prompt.off {
            "off".to_string()
        } else {
            "in use".to_string()
        };
        let mut about = h_flex().gap_2().child(div().when(!prompt.used(), |title| title.text_color(theme.muted_foreground)).child(prompt.title.clone())).child(div().text_xs().text_color(theme.muted_foreground).child(prompt.name.clone()));
        if let Some(source) = source {
            about = about.child(div().text_xs().text_color(theme.muted_foreground).child(source));
        }
        let mut words = v_flex().flex_1().min_w_0().child(about);
        if prompt.text != prompt.title {
            words = words.child(div().text_xs().text_color(theme.muted_foreground).truncate().child(prompt.text.lines().next().unwrap_or("").to_string()));
        }
        let mut line = h_flex().id(SharedString::from(format!("prompt-row-{name}"))).test_support().aria_label(format!("{} · {name} · {state}", prompt.title)).gap_2().py_1().border_b_1().border_color(theme.border).child(words);
        if prompt.own {
            let (edit, remove) = (prompt.clone(), prompt.clone());
            line = line
                .child(Button::new(SharedString::from(format!("prompt-edit-{name}"))).ghost().small().label("Edit…").on_click(cx.listener(move |this, _, window, cx| this.edit(Some(edit.clone()), window, cx))))
                .child(Button::new(SharedString::from(format!("prompt-remove-{name}"))).ghost().small().label("Remove…").on_click(cx.listener(move |this, _, window, cx| {
                    this.removing = Some(remove.clone());
                    window.focus(&this.focus, cx);
                    cx.notify();
                })));
        } else if prompt.replaced {
            line = line.child(div().text_xs().text_color(theme.muted_foreground).child("replaced by a prompt of the same name"));
        } else if prompt.off && !here {
            let at = match prompt.off_at.as_deref() {
                Some("app") | None => "the application".to_string(),
                Some(path) => format!("“{path}”"),
            };
            line = line.child(div().text_xs().text_color(theme.muted_foreground).child(format!("off at {at}")));
        } else {
            let (off, switched) = (prompt.off, name.clone());
            line = line.child(Button::new(SharedString::from(format!("prompt-use-{name}"))).small().when(!off, |button| button.primary()).label(if off { "Off" } else { "In use" }).tooltip(if off { format!("Switched off for {}", self.level_name()) } else { format!("In use; switch it off for {}", self.level_name()) }).on_click(cx.listener(move |this, _, window, cx| this.run(if off { "on" } else { "off" }, vec![switched.clone()], None, From::Page, window, cx))));
        }
        line.into_any_element()
    }

    fn form(&self, edit: &Edit, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let tick = |on: bool, label: &str| format!("{} {label}", if on { "☑" } else { "☐" });
        let mut form = v_flex()
            .id("prompt-form")
            .test_support()
            .aria_label(if edit.original.is_some() { "Change the prompt" } else { "New prompt" })
            .gap_2()
            .p_3()
            .rounded_md()
            .border_1()
            .border_color(theme.border)
            .child(div().font_weight(FontWeight::SEMIBOLD).child(if edit.original.is_some() { "Change the prompt" } else { "New prompt" }))
            .child(Input::new(&edit.title).id("prompt-title").small())
            .child(Input::new(&edit.name).id("prompt-name").small())
            .child(div().text_xs().text_color(theme.muted_foreground).child("The name is what the prompt is known by: a prompt with the name of one from above is used in its place."));
        if self.chooses() {
            form = form.child(
                h_flex()
                    .gap_2()
                    .child(div().text_sm().child("Shown"))
                    .child(Button::new("prompt-in-collections").small().label(tick(edit.in_collections, "in project collections")).on_click(cx.listener(|this, _, _, cx| {
                        if let Some(edit) = &mut this.editing {
                            edit.in_collections = !edit.in_collections;
                        }
                        cx.notify();
                    })))
                    .child(Button::new("prompt-in-projects").small().label(tick(edit.in_projects, "in projects")).on_click(cx.listener(|this, _, _, cx| {
                        if let Some(edit) = &mut this.editing {
                            edit.in_projects = !edit.in_projects;
                        }
                        cx.notify();
                    }))),
            );
        } else {
            form = form.child(div().text_xs().text_color(theme.muted_foreground).child("A project's prompt is shown at that project only."));
        }
        let text = edit.text.clone();
        form = form.child(div().id("prompt-text").test_support().aria_label("Text").on_click(move |_, window, cx| text.update(cx, |input, cx| input.focus(window, cx))).child(Textarea::new(&edit.text)));
        if let Some(problem) = &edit.problem {
            form = form.child(div().id("prompt-problem").test_support().aria_label(problem.clone()).text_sm().text_color(theme.danger).child(problem.clone()));
        }
        form.child(
            h_flex()
                .gap_2()
                .justify_end()
                .child(div().flex_1().min_w_0().text_xs().text_color(theme.muted_foreground).child("⌘Return saves; Escape gives up."))
                .child(Button::new("prompt-cancel").small().label("Cancel").on_click(cx.listener(|this, _, window, cx| this.cancel(window, cx))))
                .child(Button::new("prompt-save").small().primary().label("Save").on_click(cx.listener(|this, _, window, cx| this.save(window, cx)))),
        )
        .into_any_element()
    }
}

impl Render for PromptsEditor {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let mut page = v_flex().gap_2();
        if let Some(problem) = &self.problem {
            page = page.child(div().id("prompts-problem").test_support().aria_label(problem.clone()).text_sm().text_color(theme.danger).child(problem.clone()));
        }
        if let Some(edit) = &self.editing {
            page = page.child(self.form(edit, cx));
        } else {
            page = page.child(
                h_flex()
                    .gap_2()
                    .child(div().flex_1().min_w_0().text_sm().text_color(theme.muted_foreground).child("Texts the assistant is asked with one click. Those of a level reach everything under it; one lower down with the same name is used in its place."))
                    .child(Button::new("prompts-new").small().label("New Prompt…").on_click(cx.listener(|this, _, window, cx| this.edit(None, window, cx)))),
            );
        }
        if let Some(prompt) = &self.removing {
            let name = prompt.name.clone();
            page = page.child(
                v_flex()
                    .id("prompt-remove-question")
                    .test_support()
                    .aria_label(format!("Remove the prompt “{}”?", prompt.title))
                    .gap_2()
                    .p_3()
                    .rounded_md()
                    .border_1()
                    .border_color(theme.danger)
                    .child(div().font_weight(FontWeight::SEMIBOLD).child(format!("Remove the prompt “{}”?", prompt.title)))
                    .child(div().text_sm().child("Its text is not kept anywhere else."))
                    .child(h_flex().gap_2().justify_end().child(Button::new("prompt-remove-no").small().label("Cancel").on_click(cx.listener(|this, _, window, cx| this.cancel(window, cx)))).child(Button::new("prompt-remove-yes").small().danger().label("Remove").on_click(cx.listener(move |this, _, window, cx| this.run("remove", vec![name.clone()], None, From::Question, window, cx))))),
            );
        }
        match &self.list {
            None if self.problem.is_none() => page = page.child(div().text_color(theme.muted_foreground).child("Reading the prompts…")),
            None => {}
            Some(list) => {
                let own: Vec<&PromptItem> = list.prompts.iter().filter(|prompt| prompt.own).collect();
                let above: Vec<&PromptItem> = list.prompts.iter().filter(|prompt| !prompt.own).collect();
                let heading = |text: String| div().pt_2().text_sm().font_weight(FontWeight::SEMIBOLD).text_color(theme.muted_foreground).child(text);
                page = page.child(heading(if list.level == "app" { "Of the application".to_string() } else { format!("Of {}", self.level_name()) }));
                if own.is_empty() {
                    page = page.child(div().id("prompts-none").test_support().aria_label("None yet.").text_sm().text_color(theme.muted_foreground).child("None yet."));
                }
                for prompt in own {
                    page = page.child(self.row(prompt, cx));
                }
                if !above.is_empty() {
                    page = page.child(heading(if list.level == "app" { "Built-in".to_string() } else { "From above".to_string() }));
                }
                for prompt in above {
                    page = page.child(self.row(prompt, cx));
                }
            }
        }
        div()
            .id("prompts-page")
            .track_focus(&self.focus)
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| this.pressed(event, window, cx)))
            .size_full()
            .overflow_y_scroll()
            .p_4()
            .child(page)
    }
}
