//! Settings ▸ Tools: which tools the assistant has. In place of upstream's app/Sources/worktree-app/ToolsView.swift.
//! The list is the assistant's own (`assistant tools`); the switches are kept in the page until "Save", which
//! runs `assistant disable / enable` through the settings model of the desk and starts the assistant again (it
//! takes its tools when it starts), after asking when answers are being written.

use gpui_kit::component::button::*;
use gpui_kit::component::input::InputEvent;
use gpui_kit::component::input::*;
use gpui_kit::component::{ActiveTheme as _, Disableable as _, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use std::collections::HashSet;
use std::sync::Arc;
use worktrail_view::commands::Error;
use worktrail_view::desk::Desk;
use worktrail_view::models::AssistantTools;

pub struct ToolSettings {
    desk: Arc<Desk>,
    list: Option<AssistantTools>,
    /// The names that are off as the page has them, saved or not.
    off: HashSet<String>,
    problem: Option<String>,
    find: Entity<InputState>,
    /// Reading or saving.
    busy: bool,
    /// Whether the user is asked about starting the assistant again while answers are being written.
    asking: bool,
    focus: FocusHandle,
    _heard: Subscription,
}

impl ToolSettings {
    pub fn new(desk: Arc<Desk>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let find = cx.new(|cx| InputState::new(window, cx).placeholder("Find a tool…"));
        let heard = cx.subscribe(&find, |_, _, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                cx.notify();
            }
        });
        let mut this = ToolSettings { desk, list: None, off: HashSet::new(), problem: None, find, busy: false, asking: false, focus: cx.focus_handle(), _heard: heard };
        this.load(window, cx);
        this
    }

    /// What takes the keys when the page is shown, so that Return and Escape reach it without a click.
    pub fn keys(&self) -> FocusHandle {
        self.focus.clone()
    }

    /// Puts the question about starting the assistant again (what "Save" does when answers are being written).
    pub fn ask(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.asking = true;
        window.focus(&self.focus, cx);
        cx.notify();
    }

    fn changed(&self) -> bool {
        self.list.as_ref().is_some_and(|list| list.off.iter().cloned().collect::<HashSet<_>>() != self.off)
    }

    /// Asks the assistant's program for its tools, away from the window's thread.
    pub fn load(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // What is switched and not saved is not thrown away by showing the page again.
        if self.busy || self.changed() {
            return;
        }
        let desk = self.desk.clone();
        self.run(move || desk.settings().assistant_tools(), window, cx);
    }

    fn run(&mut self, work: impl FnOnce() -> Result<AssistantTools, Error> + Send + 'static, window: &mut Window, cx: &mut Context<Self>) {
        self.busy = true;
        cx.notify();
        let done = cx.background_spawn(async move { work() });
        cx.spawn_in(window, async move |this, cx| {
            let answer = done.await;
            let _ = this.update(cx, |this, cx| {
                this.busy = false;
                match answer {
                    Ok(list) => {
                        this.off = list.off.iter().cloned().collect();
                        this.list = Some(list);
                        this.problem = None;
                    }
                    Err(error) => this.problem = Some(error.message),
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// "Save": at once when no answer is being written, else after the user's yes.
    fn save(&mut self, agreed: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(list) = &self.list else { return };
        if self.busy || !self.changed() {
            return;
        }
        if !agreed && !self.desk.assistant().snapshot().tasks.is_empty() {
            self.ask(window, cx);
            return;
        }
        self.asking = false;
        let change = list.change(&self.off);
        let desk = self.desk.clone();
        self.run(move || desk.settings().switch_tools(&change.disable, &change.enable), window, cx);
    }

    fn pressed(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        // Return in the search field is the field's: saving starts the assistant again, so it is never a by-product
        // of looking for a tool.
        if event.keystroke.modifiers.modified() || self.find.read(cx).focus_handle(cx).is_focused(window) {
            return;
        }
        match (event.keystroke.key.as_str(), self.asking) {
            ("enter", true) => self.save(true, window, cx),
            ("escape", true) => {
                self.asking = false;
                cx.notify();
            }
            // Return saves, as the page's default button.
            ("enter", false) if self.changed() => self.save(false, window, cx),
            _ => return,
        }
        cx.stop_propagation();
    }

    fn switch(&mut self, names: Vec<String>, on: bool, cx: &mut Context<Self>) {
        // While a save is on its way its answer is what the page will show: a switch then would be lost.
        if self.busy {
            return;
        }
        for name in names {
            if on {
                self.off.remove(&name);
            } else {
                self.off.insert(name);
            }
        }
        // With nothing left to save there is nothing to ask about.
        if !self.changed() {
            self.asking = false;
        }
        cx.notify();
    }
}

impl Render for ToolSettings {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let mut page = v_flex().gap_2();
        if let Some(problem) = &self.problem {
            page = page.child(
                h_flex()
                    .gap_2()
                    .child(div().id("tools-problem").test_support().aria_label(problem.clone()).flex_1().min_w_0().text_sm().text_color(theme.danger).child(if self.list.is_none() { format!("The assistant's tools could not be listed. {problem}") } else { problem.clone() }))
                    .child(Button::new("tools-again").small().label("Try Again").on_click(cx.listener(|this, _, window, cx| {
                        this.busy = false;
                        let desk = this.desk.clone();
                        this.run(move || desk.settings().assistant_tools(), window, cx);
                    }))),
            );
        }
        let Some(list) = &self.list else {
            if self.problem.is_none() {
                page = page.child(div().text_color(theme.muted_foreground).child("Asking the assistant for its tools…"));
            }
            return div().id("tools-page").size_full().p_4().child(page);
        };
        let changed = self.changed();
        let state = format!("{} of {} on", list.tools.len() - self.off.iter().filter(|name| list.tools.iter().any(|tool| &tool.name == *name)).count(), list.tools.len());
        page = page
            .child(div().text_sm().text_color(theme.muted_foreground).child("The tools the assistant is given. One that is off is not given to the model at all; a new tool starts on. The assistant takes its tools when it starts."))
            .child(h_flex().gap_2().child(div().flex_1().child(Input::new(&self.find).id("tools-find").small())).child(div().id("tools-count").test_support().aria_label(state.clone()).text_sm().text_color(theme.muted_foreground).child(state)));
        if !list.unknown.is_empty() {
            page = page.child(div().id("tools-unknown").text_xs().text_color(theme.muted_foreground).child(format!("The saved list names {}, which this assistant does not have. It switches nothing off and goes with the next save.", list.unknown.join(", "))));
        }
        if self.asking {
            let tasks = self.desk.assistant().snapshot().tasks.len();
            let what = if tasks == 1 { "An answer is".to_string() } else { format!("{tasks} answers are") };
            page = page.child(
                v_flex()
                    .id("tools-question")
                    .test_support()
                    .aria_label("Start the assistant again?")
                    .gap_2()
                    .p_3()
                    .rounded_md()
                    .border_1()
                    .border_color(theme.danger)
                    .child(div().font_weight(FontWeight::SEMIBOLD).child("Start the assistant again?"))
                    .child(div().text_sm().child(format!("{what} being written. The assistant takes its tools when it starts, so saving starts it again and stops what it is writing.")))
                    .child(
                        h_flex()
                            .gap_2()
                            .justify_end()
                            .child(Button::new("tools-question-no").small().label("Cancel").on_click(cx.listener(|this, _, _, cx| {
                                this.asking = false;
                                cx.notify();
                            })))
                            .child(Button::new("tools-question-yes").small().primary().label("Save and Start Again").on_click(cx.listener(|this, _, window, cx| this.save(true, window, cx)))),
                    ),
            );
        }
        let wanted = self.find.read(cx).value().to_string();
        let mut rows = v_flex().gap_1();
        for group in list.groups(&wanted) {
            let names: Vec<String> = group.tools.iter().map(|tool| tool.name.clone()).collect();
            let (all_on, all_off) = (names.clone(), names);
            let title = group.title.clone();
            rows = rows.child(
                h_flex()
                    .pt_2()
                    .gap_2()
                    .child(div().flex_1().text_sm().font_weight(FontWeight::SEMIBOLD).text_color(theme.muted_foreground).child(title.clone()))
                    .child(Button::new(SharedString::from(format!("tools-on-{title}"))).ghost().small().label("All On").on_click(cx.listener(move |this, _, _, cx| this.switch(all_on.clone(), true, cx))))
                    .child(Button::new(SharedString::from(format!("tools-off-{title}"))).ghost().small().label("All Off").on_click(cx.listener(move |this, _, _, cx| this.switch(all_off.clone(), false, cx)))),
            );
            for tool in group.tools {
                let on = !self.off.contains(&tool.name);
                let name = tool.name.clone();
                rows = rows.child(
                    h_flex()
                        .id(SharedString::from(format!("tool-row-{name}")))
                        .test_support()
                        .aria_label(format!("{name} · {} · {}", if tool.changes { "changes" } else { "reads" }, if on { "on" } else { "off" }))
                        .gap_2()
                        .py_1()
                        .border_b_1()
                        .border_color(theme.border)
                        .child(Button::new(SharedString::from(format!("tool-{name}"))).small().when(on, |button| button.primary()).label(if on { "On" } else { "Off" }).tooltip(tool.description.clone()).on_click(cx.listener(move |this, _, _, cx| this.switch(vec![name.clone()], !on, cx))))
                        .child(div().when(!on, |text| text.text_color(theme.muted_foreground)).child(tool.name.clone()))
                        .child(div().px_1().rounded_sm().border_1().border_color(theme.border).text_xs().text_color(if tool.changes { theme.danger } else { theme.muted_foreground }).child(if tool.changes { "changes" } else { "reads" }))
                        .child(div().flex_1().min_w_0().truncate().text_xs().text_color(theme.muted_foreground).child(tool.summary())),
                );
            }
        }
        let every: Vec<String> = list.tools.iter().map(|tool| tool.name.clone()).collect();
        let saved: Vec<String> = list.off.clone();
        let footer = if self.busy { "Saving…" } else if changed { "Not saved yet. Saving starts the assistant again." } else { "Saved." };
        v_flex()
            .id("tools-page")
            .track_focus(&self.focus)
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| this.pressed(event, window, cx)))
            .size_full()
            .child(div().id("tools-list").flex_1().min_h_0().overflow_y_scroll().p_4().child(page.child(rows)))
            .child(
                h_flex()
                    .px_4()
                    .py_2()
                    .gap_2()
                    .border_t_1()
                    .border_color(theme.border)
                    .child(div().id("tools-state").test_support().aria_label(footer).flex_1().text_sm().text_color(theme.muted_foreground).child(footer))
                    .child(Button::new("tools-all-on").small().label("All On").on_click(cx.listener(move |this, _, _, cx| this.switch(every.clone(), true, cx))))
                    .child(Button::new("tools-revert").small().label("Revert").disabled(!changed).on_click(cx.listener(move |this, _, _, cx| {
                        this.off = saved.iter().cloned().collect();
                        this.asking = false;
                        cx.notify();
                    })))
                    .child(Button::new("tools-save").small().primary().label("Save").disabled(!changed || self.busy).on_click(cx.listener(|this, _, window, cx| this.save(false, window, cx)))),
            )
    }
}
