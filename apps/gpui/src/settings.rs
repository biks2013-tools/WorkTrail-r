//! The Settings window. Of its pages General and Hot Keys are built; the others say so. General shows every setting
//! the tool reports (`config show`, `config check`) and saves through `config set` / `config unset`: the
//! application never writes the tool's `.env` itself, and a secret is never read back.

use crate::keys::{self, Keys};
use gpui_kit::assets::IconName;
use gpui_kit::component::button::*;
use gpui_kit::component::input::InputEvent;
use gpui_kit::component::input::*;
use gpui_kit::component::{ActiveTheme as _, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use serde_json::Value;
use std::sync::Arc;
use worktrail_view::commands::{Call, Commands, Error};
use worktrail_view::desk::Desk;
use worktrail_view::places::sync_service;
use worktrail_view::shortcuts::{FixedShortcut, ShortcutAction, ShortcutGroup};

/// What the Settings window works with: the tool's commands, the desk that tells the windows, the user's home.
pub struct Tool {
    commands: Arc<dyn Commands>,
    desk: Arc<Desk>,
    home: String,
}

impl Global for Tool {}

pub fn init(commands: Arc<dyn Commands>, desk: Arc<Desk>, home: String, cx: &mut App) {
    cx.set_global(Tool { commands, desk, home });
}

/// The settings that have a page of their own: not on General.
const ELSEWHERE: [&str; 3] = ["AGENT_LLM_PROVIDER", "AGENT_LLM_MODEL", "AGENT_TOOLS_OFF"];

/// One setting as the tool reports it, with the field its value is written in.
struct Row {
    key: String,
    what: String,
    set: bool,
    secret: bool,
    /// Where its value comes from ("shell", "tool file", …), when it has one.
    source: Option<String>,
    /// What `config check` says of it, and whether that is good.
    finding: Option<(bool, String)>,
    field: Entity<InputState>,
    /// The value the field was given when it was made: text that differs from it is the user's, not saved yet.
    shown: String,
}

const PAGES: [&str; 5] = ["General", "Models", "Hot Keys", "Prompts", "Tools"];

pub struct Settings {
    page: &'static str,
    find: Entity<InputState>,
    /// The operation whose key is being asked for: the next key pressed is it.
    recording: Option<ShortcutAction>,
    problem: Option<String>,
    focus: FocusHandle,
    /// General: the settings, what could not be read or saved, and a tree folder that waits for the user's yes
    /// because a cloud service syncs it (the folder, the service).
    rows: Vec<Row>,
    general_problem: Option<String>,
    synced: Option<(String, String)>,
    /// What the last check found, by setting (none: not checked), and whether one is running.
    findings: Option<Vec<(String, bool, String)>>,
    checking: bool,
    /// The setting whose field was just saved or taken away: it shows what the tool reports, the others keep
    /// what is written in them.
    saved: Option<String>,
    /// Prompts: the editor of the application's level, made when the page is first shown.
    prompts: Option<Entity<crate::prompts::PromptsEditor>>,
    /// Tools: the assistant's tools and their switches, made when the page is first shown.
    tools: Option<Entity<crate::tools::ToolSettings>>,
    /// Models: the assistant's providers and models, made when the page is first shown.
    models: Option<Entity<crate::models::ModelSettings>>,
    _fields: Vec<Subscription>,
    _heard: Subscription,
}

impl Settings {
    /// The Tools page, once it was shown (for a test).
    pub fn tools(&self) -> Option<Entity<crate::tools::ToolSettings>> {
        self.tools.clone()
    }

    /// The editor of the Prompts page, once that page was shown (for a test).
    pub fn prompts(&self) -> Option<Entity<crate::prompts::PromptsEditor>> {
        self.prompts.clone()
    }

    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Settings {
        let find = cx.new(|cx| InputState::new(window, cx).placeholder("Find an operation or a key"));
        let heard = cx.subscribe_in(&find, window, |_, _, event: &InputEvent, _, cx| {
            if matches!(event, InputEvent::Change) {
                cx.notify();
            }
        });
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        Settings { page: "Hot Keys", find, recording: None, problem: None, focus, rows: Vec::new(), general_problem: None, synced: None, findings: None, checking: false, saved: None, prompts: None, tools: None, models: None, _fields: Vec::new(), _heard: heard }
    }

    fn done(&mut self, result: Result<(), String>, cx: &mut Context<Self>) {
        self.problem = result.err();
        self.recording = None;
        cx.notify();
    }

    /// A key pressed while one is asked for. Escape alone gives up; a modifier alone is waited through.
    fn pressed(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        // The question about a synced folder answers to Return and Escape.
        if self.synced.is_some() && !event.keystroke.modifiers.modified() {
            match event.keystroke.key.as_str() {
                "enter" => self.answer_synced(true, window, cx),
                "escape" => self.answer_synced(false, window, cx),
                _ => return,
            }
            cx.stop_propagation();
            return;
        }
        let Some(action) = self.recording else { return };
        cx.stop_propagation();
        let stroke = &event.keystroke;
        if stroke.key == "escape" && !stroke.modifiers.modified() {
            self.recording = None;
            cx.notify();
            return;
        }
        let Some(shortcut) = keys::shortcut_of(stroke) else { return };
        let result = keys::set(action, Some(shortcut), cx);
        self.done(result, cx);
    }

    /// Reads the settings again, away from the window's thread.
    fn load(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let commands = cx.global::<Tool>().commands.clone();
        // Only what is set, and from where. The check of the settings runs programs (the mail command's sign-in
        // among them), so it waits for its button.
        let read = cx.background_spawn(async move { commands.run(&Call::new(["config", "show"])) });
        cx.spawn_in(window, async move |this, cx| {
            let shown = read.await;
            let _ = this.update_in(cx, |this, window, cx| this.loaded(shown, window, cx));
        })
        .detach();
    }

    /// Checks the settings (`config check`: whether each folder and program is there, and the mailbox's sign-in),
    /// when the user asks.
    fn check(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let commands = cx.global::<Tool>().commands.clone();
        self.checking = true;
        cx.notify();
        let read = cx.background_spawn(async move { commands.run(&Call::new(["config", "check"])) });
        cx.spawn_in(window, async move |this, cx| {
            let checked = read.await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.checking = false;
                match checked {
                    Ok(checked) => {
                        this.findings = Some(checked.get("findings").and_then(Value::as_array).into_iter().flatten().filter_map(|finding| Some((finding.get("key")?.as_str()?.to_string(), finding.get("ok")?.as_bool()?, finding.get("message")?.as_str()?.to_string()))).collect());
                        this.load(window, cx);
                    }
                    Err(error) => this.general_problem = Some(error.message),
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn loaded(&mut self, shown: Result<Value, Error>, window: &mut Window, cx: &mut Context<Self>) {
        let shown = match shown {
            Ok(shown) => shown,
            Err(error) => {
                self.general_problem = Some(error.message);
                cx.notify();
                return;
            }
        };
        let findings = self.findings.clone().unwrap_or_default();
        let (mut rows, mut heard) = (Vec::new(), Vec::new());
        for setting in shown.get("settings").and_then(Value::as_array).into_iter().flatten() {
            let text = |name: &str| setting.get(name).and_then(Value::as_str).map(str::to_string);
            let flag = |name: &str| setting.get(name).and_then(Value::as_bool) == Some(true);
            let Some(key) = text("key") else { continue };
            if ELSEWHERE.iter().any(|other| key.ends_with(other)) {
                continue;
            }
            let (set, secret) = (flag("set"), flag("secret"));
            // A secret is never read back: its field starts empty and says only whether one is kept.
            let hint = if secret && set { "Kept; never shown. Write a new one to replace it." } else { "Not set" };
            let value = if secret { String::new() } else { text("value").unwrap_or_default() };
            // What is written in another setting's field and not saved yet stays as it is.
            let before = self.rows.iter().find(|row| row.key == key);
            let unsaved = before.map(|row| row.field.read(cx).value().to_string()).filter(|written| Some(key.as_str()) != self.saved.as_deref() && !written.is_empty() && *written != before.map_or("", |row| row.shown.as_str()));
            let shown = value.clone();
            let field = cx.new(|cx| InputState::new(window, cx).placeholder(hint).masked(secret).default_value(unsaved.unwrap_or(value)));
            let name = key.clone();
            heard.push(cx.subscribe_in(&field, window, move |this: &mut Settings, _, event: &InputEvent, window, cx| {
                if matches!(event, InputEvent::PressEnter { .. }) {
                    this.save(&name, false, window, cx);
                }
            }));
            let finding = findings.iter().find(|(of, _, _)| *of == key).map(|(_, ok, message)| (*ok, message.clone()));
            rows.push(Row { key, what: text("what").unwrap_or_default(), set, secret, source: text("source"), finding, field, shown });
        }
        self.saved = None;
        self.rows = rows;
        self._fields = heard;
        cx.notify();
    }

    /// Runs one `config …` command away from the window's thread, then tells the windows and reads again.
    fn change(&mut self, call: Call, root: Option<String>, window: &mut Window, cx: &mut Context<Self>) {
        let tool = cx.global::<Tool>();
        let (commands, desk) = (tool.commands.clone(), tool.desk.clone());
        let done = cx.background_spawn(async move {
            let answer = commands.run(&call);
            if answer.is_ok() {
                // Every window reads everything again with the new settings; a new tree folder is shown in all.
                match &root {
                    Some(root) => desk.root_changed(root),
                    None => desk.settings_changed(),
                }
            }
            answer
        });
        cx.spawn_in(window, async move |this, cx| {
            let answer = done.await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.general_problem = answer.err().map(|error| error.message);
                this.findings = None;
                this.load(window, cx);
                cx.notify();
            });
        })
        .detach();
    }

    /// Keeps what is written in a setting's field. The tree's folder, when a cloud service syncs it, waits for the
    /// user's yes first (`agreed`).
    fn save(&mut self, key: &str, agreed: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(row) = self.rows.iter().find(|row| row.key == key) else { return };
        let value = row.field.read(cx).value().trim().to_string();
        if value.is_empty() {
            self.general_problem = Some(format!("Write a value for {key}, or take it away with “Unset”."));
            cx.notify();
            return;
        }
        let root = key.ends_with("_ROOT");
        // Under a `--root` of the launch the saved folder is not the one in use: the windows keep theirs. (What the
        // tool's file holds is above the shell's value, so over that it does apply.)
        let applies = !cx.global::<Tool>().desk.launch_overrides().iter().any(|flag| flag == "--root");
        if root && !agreed && let Some(service) = sync_service(&value, &cx.global::<Tool>().home) {
            self.synced = Some((value, service));
            window.focus(&self.focus, cx);
            cx.notify();
            return;
        }
        self.saved = Some(key.to_string());
        // A secret goes to the command on its input, never among its words.
        let call = if row.secret { Call::new(["config", "set", key, "-"]).input(value.clone()) } else { Call::new(["config", "set", key, value.as_str()]) };
        self.change(call, (root && applies).then_some(value), window, cx);
    }

    fn answer_synced(&mut self, yes: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(_) = self.synced.take() else { return };
        if yes && let Some(key) = self.rows.iter().find(|row| row.key.ends_with("_ROOT")).map(|row| row.key.clone()) {
            self.save(&key, true, window, cx);
        }
        cx.notify();
    }

    fn general(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let mut page = v_flex().gap_2().child(
            h_flex()
                .gap_2()
                .child(Button::new("check-settings").small().label(if self.checking { "Checking…" } else { "Check the Settings" }).on_click(cx.listener(|this, _, window, cx| this.check(window, cx))))
                .child(div().id("check-state").test_support().aria_label(match &self.findings { None => "not checked", Some(_) => "checked" }).text_xs().text_color(theme.muted_foreground).child(match &self.findings {
                    None => "Looks for each folder and program, and asks the mail command whether it is signed in.".to_string(),
                    Some(findings) => {
                        let here = |key: &String| self.rows.iter().any(|row| row.key == *key);
                        let (red, other) = (findings.iter().filter(|(key, ok, _)| !ok && here(key)).count(), findings.iter().filter(|(key, ok, _)| !ok && !here(key)).count());
                        let elsewhere = if other > 0 { format!(" {other} more of the assistant's (its model, its program) on the other pages.") } else { String::new() };
                        if red == 0 { format!("Everything on this page is in order.{elsewhere}") } else { format!("{red} to look at, in red below.{elsewhere}") }
                    }
                })),
        );
        let overrides = cx.global::<Tool>().desk.launch_overrides();
        if !overrides.is_empty() {
            page = page.child(div().id("general-overrides").text_sm().text_color(theme.muted_foreground).child(format!("The application was started with {}: that holds over what is saved here, until it is started without it.", overrides.join(", "))));
        }
        if let Some(problem) = &self.general_problem {
            page = page.child(div().id("general-problem").test_support().aria_label(problem.clone()).text_sm().text_color(theme.danger).child(problem.clone()));
        }
        if let Some((folder, service)) = &self.synced {
            page = page.child(
                v_flex()
                    .id("synced-question")
                    .test_support()
                    .aria_label(format!("This folder is synced by {service}"))
                    .p_3()
                    .gap_2()
                    .rounded_md()
                    .border_1()
                    .border_color(theme.danger)
                    .child(div().font_weight(FontWeight::SEMIBOLD).child(format!("This folder is synced by {service}")))
                    .child(div().text_sm().child(format!("{folder}\n\nThe tree holds copies of work correspondence. Use a synced folder only if that is what you decided.")))
                    .child(h_flex().gap_2().justify_end().child(Button::new("synced-no").label("Cancel").on_click(cx.listener(|this, _, window, cx| this.answer_synced(false, window, cx)))).child(Button::new("synced-yes").primary().label("Use This Folder").on_click(cx.listener(|this, _, window, cx| this.answer_synced(true, window, cx))))),
            );
        }
        if self.rows.is_empty() && self.general_problem.is_none() {
            page = page.child(div().text_color(theme.muted_foreground).child("Reading the settings…"));
        }
        for row in &self.rows {
            let key = row.key.clone();
            let state = match (&row.source, row.set) {
                (Some(source), true) => format!("set ({source})"),
                (_, true) => "set".to_string(),
                _ => "not set".to_string(),
            };
            // The shell's value is the lowest: said, so that it is clear where the value shown comes from.
            let shell = row.source.as_deref() == Some("shell");
            let (save, unset) = (key.clone(), key.clone());
            page = page.child(
                v_flex()
                    .id(SharedString::from(format!("row-{key}")))
                    .test_support()
                    .aria_label(format!("{key}: {state}"))
                    .gap_1()
                    .pb_2()
                    .border_b_1()
                    .border_color(theme.border)
                    .child(
                        h_flex()
                            .gap_2()
                            .child({
                                // Its state at a glance: not set, set, found by the check, or a problem.
                                let (icon, said, color) = match (&row.finding, row.set) {
                                    (Some((false, _)), _) => (IconName::TriangleAlert, "a problem", theme.danger),
                                    (_, false) => (IconName::CircleDashed, "not set", theme.muted_foreground),
                                    (Some((true, _)), true) => (IconName::CircleCheck, "found", theme.success),
                                    (None, true) => (IconName::CircleCheck, "set", theme.muted_foreground),
                                };
                                div().id(SharedString::from(format!("state-{key}"))).test_support().aria_label(said).text_color(color).child(crate::icons::icon(icon))
                            })
                            .child(div().font_weight(FontWeight::SEMIBOLD).child(key.clone()))
                            .child(div().text_xs().text_color(theme.muted_foreground).child(state)),
                    )
                    .child(div().text_sm().text_color(theme.muted_foreground).child(row.what.clone()))
                    .child(
                        h_flex()
                            .gap_2()
                            .when(!key.ends_with("CLAUDE_TERMINAL"), |line| {
                                line.child(div().flex_1().child(Input::new(&row.field).id(SharedString::from(format!("setting-{key}"))).small().when(row.secret, |input| input.mask_toggle())))
                                    .child(Button::new(SharedString::from(format!("save-{key}"))).small().label("Save").on_click(cx.listener(move |this, _, window, cx| this.save(&save, false, window, cx))))
                            })
                            // Where Claude Code opens: one of three, saved when chosen ("Not set" takes the value away).
                            .when(key.ends_with("CLAUDE_TERMINAL"), |line| {
                                let now = if row.set { row.shown.clone() } else { String::new() };
                                line.children([("", "Not set"), ("cmux", "cmux"), ("ghostty", "Ghostty"), ("herdr", "herdr")].into_iter().map(|(value, title)| {
                                    let key = key.clone();
                                    Button::new(SharedString::from(format!("terminal-{}", if value.is_empty() { "none" } else { value })))
                                        .small()
                                        .label(if now == value { format!("✓ {title}") } else { title.to_string() })
                                        .when(now == value, |button| button.primary())
                                        .when(now != value, |button| button.ghost())
                                        .on_click(cx.listener(move |this, _, window, cx| {
                                            if value.is_empty() {
                                                this.saved = Some(key.clone());
                                                this.change(Call::new(["config", "unset", key.as_str()]), None, window, cx);
                                            } else {
                                                this.chosen(&key, value, window, cx);
                                            }
                                        }))
                                }))
                            })
                            .children(path_kind(&key).map(|(folders, _)| {
                                let chosen = key.clone();
                                Button::new(SharedString::from(format!("choose-{key}"))).ghost().small().label("Choose…").on_click(cx.listener(move |this, _, window, cx| this.choose(chosen.clone(), folders, window, cx)))
                            }))
                            .when(row.set && !shell && !key.ends_with("CLAUDE_TERMINAL"), |line| {
                                line.child(Button::new(SharedString::from(format!("unset-{key}"))).ghost().small().label("Unset").on_click(cx.listener(move |this, _, window, cx| {
                                    this.saved = Some(unset.clone());
                                    let call = Call::new(["config", "unset", unset.as_str()]);
                                    this.change(call, None, window, cx);
                                })))
                            }),
                    )
                    .when(shell, |line| line.child(div().text_xs().text_color(theme.muted_foreground).child("Taken from the shell. A value saved here holds over it.")))
                    .children(row.finding.as_ref().filter(|(ok, _)| !ok).map(|(_, message)| div().text_xs().text_color(theme.danger).child(message.clone()))),
            );
        }
        div().id("general-page").size_full().overflow_y_scroll().p_4().child(page).into_any_element()
    }

    /// The open panel of a setting that is a folder, a program or an application ("Use"); what is chosen is written
    /// in the field and saved, as if typed.
    fn choose(&mut self, key: String, folders: bool, window: &mut Window, cx: &mut Context<Self>) {
        let asked = cx.prompt_for_paths(PathPromptOptions { files: !folders, directories: folders, multiple: false, prompt: Some("Use".into()) });
        cx.spawn_in(window, async move |this, cx| {
            let Ok(Ok(Some(paths))) = asked.await else { return };
            let Some(path) = paths.into_iter().next() else { return };
            let _ = this.update_in(cx, |this, window, cx| this.chosen(&key, &path.to_string_lossy(), window, cx));
        })
        .detach();
    }

    /// A path chosen for a setting: written in its field and saved.
    pub fn chosen(&mut self, key: &str, path: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(row) = self.rows.iter().find(|row| row.key == key) else { return };
        row.field.clone().update(cx, |field, cx| field.set_value(path.to_string(), window, cx));
        self.save(key, false, window, cx);
    }

    fn hot_keys(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let map = cx.global::<Keys>().map.clone();
        let wanted = self.find.read(cx).value().to_lowercase();
        let mut page = v_flex().gap_1().child(h_flex().gap_2().child(div().flex_1().child(Input::new(&self.find).cleanable(true).id("keys-find").small())).child(Button::new("restore-all").small().label("Restore All Defaults").on_click(cx.listener(|this, _, _, cx| {
            let result = keys::reset(None, cx);
            this.done(result, cx);
        }))));
        if let Some(problem) = &self.problem {
            page = page.child(div().id("keys-problem").test_support().aria_label(problem.clone()).text_sm().text_color(theme.danger).child(problem.clone()));
        }
        for group in ShortcutGroup::ALL {
            let rows: Vec<ShortcutAction> = ShortcutAction::ALL.into_iter().filter(|action| action.group() == group).filter(|action| wanted.is_empty() || action.title().to_lowercase().contains(&wanted) || map.display(*action).to_lowercase().contains(&wanted)).collect();
            if rows.is_empty() {
                continue;
            }
            page = page.child(div().pt_2().text_sm().font_weight(FontWeight::SEMIBOLD).text_color(theme.muted_foreground).child(group.title()));
            for action in rows {
                let id = action.id();
                let recording = self.recording == Some(action);
                let shown = if recording { "Press keys…".to_string() } else { map.display(action) };
                let key = Button::new(SharedString::from(format!("key-{id}"))).small().label(if shown.is_empty() { "—".to_string() } else { shown.clone() });
                page = page.child(
                    h_flex()
                        .id(SharedString::from(format!("keys-row-{id}")))
                        .test_support()
                        .aria_label(format!("{}: {shown}", action.title()))
                        .h(px(30.))
                        .gap_2()
                        .border_b_1()
                        .border_color(theme.border)
                        .child(div().flex_1().min_w_0().truncate().child(action.title()))
                        .child(if recording { key.primary() } else { key }.on_click(cx.listener(move |this, _, window, cx| {
                            // The window itself takes the next key.
                            window.focus(&this.focus, cx);
                            this.recording = Some(action);
                            this.problem = None;
                            cx.notify();
                        })))
                        .child(Button::new(SharedString::from(format!("clear-{id}"))).ghost().small().label("No Key").on_click(cx.listener(move |this, _, _, cx| {
                            let result = keys::set(action, None, cx);
                            this.done(result, cx);
                        })))
                        .when(map.is_customized(action), |row| {
                            row.child(Button::new(SharedString::from(format!("default-{id}"))).ghost().small().label("Default").on_click(cx.listener(move |this, _, _, cx| {
                                let result = keys::reset(Some(action), cx);
                                this.done(result, cx);
                            })))
                        }),
                );
            }
        }
        page = page.child(div().pt_3().text_sm().font_weight(FontWeight::SEMIBOLD).text_color(theme.muted_foreground).child("Fixed keys"));
        for fixed in FixedShortcut::all().into_iter().filter(|fixed| wanted.is_empty() || fixed.title.to_lowercase().contains(&wanted)) {
            page = page.child(h_flex().h(px(26.)).gap_2().text_color(theme.muted_foreground).child(div().flex_1().child(fixed.title.clone())).child(fixed.shortcut.display()));
        }
        div().id("keys-page").size_full().overflow_y_scroll().p_4().child(page).into_any_element()
    }
}

impl Render for Settings {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let page = self.page;
        v_flex()
            .id("settings")
            .key_context("Settings")
            .track_focus(&self.focus)
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| this.pressed(event, window, cx)))
            .size_full()
            .bg(theme.background)
            .text_color(theme.foreground)
            .child(h_flex().px_3().gap_1().border_b_1().border_color(theme.border).children(PAGES.into_iter().map(|name| {
                let selected = name == page;
                div()
                    .id(SharedString::from(format!("settings-{}", name.to_lowercase().replace(' ', "-"))))
                    .test_support()
                    .aria_label(name)
                    .px_2()
                    .py_1()
                    .border_b_2()
                    .border_color(if selected { theme.primary } else { gpui_kit::transparent_black() })
                    .when(!selected, |tab| tab.text_color(theme.muted_foreground))
                    .child(name)
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.page = name;
                        this.recording = None;
                        if name == "General" {
                            this.load(window, cx);
                        }
                        if name == "Models" && this.models.is_none() {
                            let tool = cx.global::<Tool>();
                            let (desk, commands) = (tool.desk.clone(), tool.commands.clone());
                            this.models = Some(cx.new(|cx| crate::models::ModelSettings::new(desk, commands, window, cx)));
                        }
                        if name == "Tools" {
                            match &this.tools {
                                Some(tools) => tools.update(cx, |tools, cx| tools.load(window, cx)),
                                None => {
                                    let desk = cx.global::<Tool>().desk.clone();
                                    this.tools = Some(cx.new(|cx| crate::tools::ToolSettings::new(desk, window, cx)));
                                }
                            }
                            // The page takes the keys: Return saves and its question answers without a click in it.
                            if let Some(keys) = this.tools.as_ref().map(|tools| tools.read(cx).keys()) {
                                window.focus(&keys, cx);
                            }
                        }
                        if name == "Prompts" && let Some(editor) = &this.prompts {
                            editor.update(cx, |editor, cx| editor.reload(window, cx));
                        }
                        if name == "Prompts" && this.prompts.is_none() {
                            let desk = cx.global::<Tool>().desk.clone();
                            this.prompts = Some(cx.new(|cx| crate::prompts::PromptsEditor::new(desk, None, window, cx)));
                        }
                        cx.notify();
                    }))
            })))
            .child(div().flex_1().min_h_0().child(match page {
                "Hot Keys" => self.hot_keys(cx),
                "General" => self.general(cx),
                "Models" if self.models.is_some() => self.models.clone().map_or_else(|| div().into_any_element(), |models| models.into_any_element()),
                "Tools" if self.tools.is_some() => self.tools.clone().map_or_else(|| div().into_any_element(), |tools| tools.into_any_element()),
                "Prompts" if self.prompts.is_some() => self.prompts.clone().map_or_else(|| div().into_any_element(), |editor| editor.into_any_element()),
                _ => div().id("settings-not-yet").test_support().aria_label("not yet").p_4().text_color(theme.muted_foreground).child("This page of Settings is not part of this build yet (plan 001, phase 7). The settings are read from the tool's .env, as the command line reads them.").into_any_element(),
            }))
    }
}

/// The one Settings window: opened, or brought to the front when it is open.
struct Open(Option<WindowHandle<gpui_kit::base::Root>>);

impl Global for Open {}

pub fn open(cx: &mut App) {
    if let Some(window) = cx.try_global::<Open>().and_then(|open| open.0)
        && window.update(cx, |_, window, _| window.activate_window()).is_ok()
    {
        return;
    }
    let options = WindowOptions { window_bounds: Some(WindowBounds::Windowed(Bounds::centered(None, size(px(820.), px(600.)), cx))), titlebar: Some(TitlebarOptions { title: Some("Settings".into()), ..Default::default() }), ..Default::default() };
    let opened = cx.open_window(options, |window, cx| {
        let view = cx.new(|cx| Settings::new(window, cx));
        cx.new(|cx| gpui_kit::base::Root::new(view, window, cx))
    });
    cx.spawn(async move |cx| match opened.await {
        Ok(window) => {
            cx.update(|cx| cx.set_global(Open(Some(window))));
        }
        Err(error) => eprintln!("worktrail-app: the Settings window: {error}"),
    })
    .detach();
}

/// Whether a setting is a path, by its name: a folder (`…_ROOT`, `…_DIR`) or a program or an application
/// (`…_COMMAND`, `…_APP`, `…_TERMINAL`); with whether a folder is chosen. Other settings are text.
pub fn path_kind(key: &str) -> Option<(bool, &'static str)> {
    // As the Swift app's settings: folders, programs and applications are chosen with the open panel; what is only
    // words (where Claude Code opens, its command and model, a key) is typed.
    let name = key.split_once('_').map_or(key, |(_, name)| name);
    match name {
        "ROOT" | "MEETINGS_DIR" => Some((true, "folder")),
        "MAIL_COMMAND" | "STUDIO_COMMAND" | "SOFFICE_COMMAND" | "CMUX_COMMAND" | "HERDR_COMMAND" | "APP_NODE" | "APP_CLI" | "APP_AGENT" => Some((false, "file")),
        "GHOSTTY_APP" => Some((false, "app")),
        _ => None,
    }
}
