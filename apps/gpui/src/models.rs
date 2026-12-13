//! Settings ▸ Models: the assistant's providers, what each needs, and the model the assistant uses. In place of the
//! Models part of upstream's app/Sources/worktree-app/SettingsView.swift. The list is the assistant's own
//! (`Talks::load_catalog`); a provider's fields are saved through `config set` (a secret on the command's input,
//! never read back), a model is tried with `Talks::test` and made the assistant's with `Talks::choose`.

use gpui_kit::component::button::*;
use gpui_kit::component::input::InputEvent;
use gpui_kit::component::input::*;
use gpui_kit::component::{ActiveTheme as _, Disableable as _, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use std::sync::Arc;
use worktrail_view::assistant::talks::Status;
use worktrail_view::assistant::{CatalogProvider, ModelTest};
use worktrail_view::commands::{Call, Commands};
use worktrail_view::desk::Desk;

pub struct ModelSettings {
    desk: Arc<Desk>,
    commands: Arc<dyn Commands>,
    /// The provider shown on the right.
    provider: Option<String>,
    /// Its fields, by variable, made when it is chosen.
    fields: Vec<(String, Entity<InputState>)>,
    filter: Entity<InputState>,
    /// The model picked in the list, and what trying it gave.
    model: Option<String>,
    tried: Option<(String, ModelTest)>,
    problem: Option<String>,
    /// Asking the assistant, saving, or trying a model.
    busy: Option<&'static str>,
    /// The fields are emptied when the work in progress ends well (a save).
    clear: bool,
    _heard: Vec<Subscription>,
}

impl ModelSettings {
    pub fn new(desk: Arc<Desk>, commands: Arc<dyn Commands>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let filter = cx.new(|cx| InputState::new(window, cx).placeholder("Find a model…"));
        let heard = cx.subscribe(&filter, |_, _, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                cx.notify();
            }
        });
        let mut this = ModelSettings { desk, commands, provider: None, fields: Vec::new(), filter, model: None, tried: None, problem: None, busy: None, clear: false, _heard: vec![heard] };
        this.load(false, window, cx);
        this
    }

    /// Asks the assistant for its providers, away from the window's thread; `again` although there is a list.
    pub fn load(&mut self, again: bool, window: &mut Window, cx: &mut Context<Self>) {
        let desk = self.desk.clone();
        self.work("Asking the assistant for its providers…", move || {
            // The model that is already the assistant's, for the marks.
            desk.assistant().configure();
            desk.assistant().load_catalog(again);
            None
        }, window, cx);
    }

    /// Runs something that waits for a program, away from the window's thread; what it gives back is a problem.
    fn work(&mut self, what: &'static str, work: impl FnOnce() -> Option<String> + Send + 'static, window: &mut Window, cx: &mut Context<Self>) {
        if self.busy.is_some() {
            return;
        }
        self.busy = Some(what);
        cx.notify();
        let done = cx.background_spawn(async move { work() });
        cx.spawn_in(window, async move |this, cx| {
            let problem = done.await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.busy = None;
                this.problem = problem;
                if std::mem::take(&mut this.clear) && this.problem.is_none() && let Some(id) = this.provider.clone() {
                    this.show(&id, window, cx);
                }
                // The first provider that is set up is shown when none was chosen (the one in use first).
                if this.provider.is_none() {
                    let seen = this.desk.assistant().snapshot();
                    let first = seen.catalog.as_ref().and_then(|catalog| {
                        let used = seen.choice.as_ref().and_then(|choice| catalog.providers.iter().find(|provider| provider.id == choice.provider));
                        used.or_else(|| catalog.providers.iter().find(|provider| provider.configured)).or(catalog.providers.first()).map(|provider| provider.id.clone())
                    });
                    if let Some(first) = first {
                        this.show(&first, window, cx);
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn shown(&self) -> Option<CatalogProvider> {
        let id = self.provider.as_ref()?;
        self.desk.assistant().snapshot().catalog?.providers.into_iter().find(|provider| &provider.id == id)
    }

    /// Shows a provider: its fields start empty (a value that is kept is never read back here).
    fn show(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.provider = Some(id.to_string());
        self.model = self.desk.assistant().snapshot().choice.filter(|choice| choice.provider == id).map(|choice| choice.model);
        self.tried = None;
        let fields = self.shown().map(|provider| provider.fields).unwrap_or_default();
        self._heard.truncate(1);
        self.fields = fields
            .into_iter()
            .map(|field| {
                // A hint is an example, said as one: it must not read as a value that is kept.
                let hint = field.hint.clone().map_or_else(|| if field.required { "Needed".to_string() } else { "Optional".to_string() }, |hint| format!("e.g. {hint}"));
                let state = cx.new(|cx| InputState::new(window, cx).placeholder(hint).masked(field.secret));
                self._heard.push(cx.subscribe_in(&state, window, |this: &mut ModelSettings, _, event: &InputEvent, window, cx| {
                    if matches!(event, InputEvent::PressEnter { secondary: false, .. }) {
                        this.save(window, cx);
                    }
                }));
                (field.key, state)
            })
            .collect();
        cx.notify();
    }

    fn revert(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(id) = self.provider.clone() {
            self.show(&id, window, cx);
        }
    }

    /// Keeps what is written in the provider's fields (an empty field is left as it is kept), then asks the
    /// assistant for its providers again: a provider that got its key has its models.
    fn save(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(provider) = self.shown() else { return };
        let written: Vec<(String, String, bool)> = self
            .fields
            .iter()
            .filter_map(|(key, state)| {
                let value = state.read(cx).value().trim().to_string();
                let secret = provider.fields.iter().find(|field| &field.key == key).is_some_and(|field| field.secret);
                (!value.is_empty()).then(|| (key.clone(), value, secret))
            })
            .collect();
        if written.is_empty() {
            self.problem = Some("Nothing is written in the fields.".to_string());
            cx.notify();
            return;
        }
        // While something else is on its way nothing is saved, and what is written stays.
        if self.busy.is_some() {
            return;
        }
        let (commands, desk) = (self.commands.clone(), self.desk.clone());
        self.work("Saving…", move || {
            for (key, value, secret) in written {
                // A secret goes to the command on its input, never among its words.
                let call = if secret { Call::new(["config", "set", key.as_str(), "-"]).input(value) } else { Call::new(["config", "set", key.as_str(), value.as_str()]) };
                if let Err(error) = commands.run(&call) {
                    return Some(error.message);
                }
            }
            desk.settings_changed();
            None
        }, window, cx);
        // The fields are empty again when it is done: what was saved is not shown.
        self.clear = true;
    }

    fn try_model(&mut self, cx: &mut Context<Self>) {
        let (Some(provider), Some(model)) = (self.provider.clone(), self.model.clone()) else { return };
        if self.busy.is_some() {
            return;
        }
        self.busy = Some("Asking the model for one word…");
        self.tried = None;
        cx.notify();
        let desk = self.desk.clone();
        let (asked_provider, asked_model) = (provider.clone(), model.clone());
        let done = cx.background_spawn(async move { desk.assistant().test(&asked_provider, &asked_model) });
        cx.spawn(async move |this, cx| {
            let answer = done.await;
            let _ = this.update(cx, |this, cx| {
                this.busy = None;
                this.tried = Some((model, answer));
                cx.notify();
            });
        })
        .detach();
    }

    fn use_model(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (Some(provider), Some(model)) = (self.provider.clone(), self.model.clone()) else { return };
        let desk = self.desk.clone();
        self.work("Saving…", move || {
            desk.assistant().choose(&provider, &model);
            let seen = desk.assistant().snapshot();
            // What the tool refused is the assistant's state; here it is said beside the button.
            match (&seen.choice, &seen.status) {
                (Some(choice), _) if choice.provider == provider && choice.model == model => None,
                (_, Status::Failed(problem)) => Some(problem.clone()),
                _ => Some("The model could not be saved.".to_string()),
            }
        }, window, cx);
    }
}

impl Render for ModelSettings {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let seen = self.desk.assistant().snapshot();
        let Some(catalog) = seen.catalog.clone() else {
            let mut page = v_flex().gap_2();
            match (&seen.catalog_problem, self.busy) {
                (_, Some(what)) => page = page.child(div().text_color(theme.muted_foreground).child(what)),
                (Some(problem), None) => {
                    page = page
                        .child(div().id("models-problem").test_support().aria_label(problem.clone()).text_sm().text_color(theme.danger).child(format!("The providers could not be listed. {problem}")))
                        .child(div().text_sm().text_color(theme.muted_foreground).child("The assistant's program and the Node.js that runs it are set on the General page."))
                        .child(h_flex().child(Button::new("models-again").small().label("Try Again").on_click(cx.listener(|this, _, window, cx| this.load(true, window, cx)))));
                }
                (None, None) => page = page.child(div().text_color(theme.muted_foreground).child("Asking the assistant for its providers…")),
            }
            return div().id("models-page").size_full().p_4().child(page);
        };
        // The list of providers, in their groups.
        let mut list = v_flex().w(px(230.)).flex_none().h_full().border_r_1().border_color(theme.border).p_2().gap_1();
        for (group, title) in [("standard", "Standard"), ("more", "More providers"), ("other", "Set up outside the app")] {
            let of: Vec<&CatalogProvider> = catalog.providers.iter().filter(|provider| provider.group == group).collect();
            if of.is_empty() {
                continue;
            }
            list = list.child(div().pt_2().text_xs().font_weight(FontWeight::SEMIBOLD).text_color(theme.muted_foreground).child(title));
            for provider in of {
                let used = seen.choice.as_ref().is_some_and(|choice| choice.provider == provider.id);
                let state = if provider.problem.is_some() { "problem" } else if provider.configured { "set up" } else { "not set up" };
                let dot = if provider.problem.is_some() { theme.danger } else if provider.configured { theme.success } else { theme.muted_foreground };
                let id = provider.id.clone();
                let chosen = self.provider.as_deref() == Some(provider.id.as_str());
                list = list.child(
                    h_flex()
                        .id(SharedString::from(format!("provider-{}", provider.id)))
                        .test_support()
                        .aria_label(format!("{} · {state}{}", provider.name, if used { " · in use" } else { "" }))
                        .gap_2()
                        .px_2()
                        .py_1()
                        .rounded_md()
                        .cursor_pointer()
                        .when(chosen, |row| row.bg(theme.accent))
                        .child(div().size(px(8.)).rounded_full().bg(dot))
                        .child(div().flex_1().min_w_0().truncate().child(provider.name.clone()))
                        .when(used, |row| row.child(div().text_xs().child("✓")))
                        .on_click(cx.listener(move |this, _, window, cx| this.show(&id, window, cx))),
                );
            }
        }
        // The provider shown.
        let mut detail = v_flex().gap_2();
        if let Some(problem) = &self.problem {
            detail = detail.child(div().id("models-problem").test_support().aria_label(problem.clone()).text_sm().text_color(theme.danger).child(problem.clone()));
        }
        if let Some(what) = self.busy {
            detail = detail.child(div().id("models-busy").text_sm().text_color(theme.muted_foreground).child(what));
        }
        match self.shown() {
            None => detail = detail.child(div().text_color(theme.muted_foreground).child("Choose a provider.")),
            Some(provider) => {
                detail = detail.child(div().id("provider-name").test_support().aria_label(provider.name.clone()).text_lg().font_weight(FontWeight::SEMIBOLD).child(provider.name.clone()));
                if let Some(note) = &provider.note {
                    detail = detail.child(div().text_sm().text_color(theme.muted_foreground).child(note.clone()));
                }
                for (key, state) in &self.fields {
                    let field = provider.fields.iter().find(|field| &field.key == key);
                    let label = field.map(|field| field.label.clone()).unwrap_or_default();
                    let secret = field.is_some_and(|field| field.secret);
                    detail = detail.child(
                        v_flex()
                            .gap_1()
                            .child(h_flex().gap_2().child(div().text_sm().child(label)).child(div().text_xs().text_color(theme.muted_foreground).child(key.clone())).when(secret, |line| line.child(div().text_xs().text_color(theme.muted_foreground).child("a secret: never shown once kept"))))
                            // A secret is shown as dots, with an eye to see what was typed.
                            .child(Input::new(state).id(SharedString::from(format!("field-{key}"))).small().when(secret, |input| input.mask_toggle())),
                    );
                }
                if !self.fields.is_empty() {
                    detail = detail.child(
                        h_flex()
                            .gap_2()
                            .child(div().flex_1().min_w_0().text_xs().text_color(theme.muted_foreground).child("An empty field is left as it is kept. Kept in the tool's settings file."))
                            .child(Button::new("provider-revert").small().label("Revert").on_click(cx.listener(|this, _, window, cx| this.revert(window, cx))))
                            .child(Button::new("provider-save").small().primary().label("Save").disabled(self.busy.is_some()).on_click(cx.listener(|this, _, window, cx| this.save(window, cx)))),
                    );
                }
                // Its models.
                detail = detail.child(div().pt_2().text_sm().font_weight(FontWeight::SEMIBOLD).text_color(theme.muted_foreground).child("Model"));
                if let Some(problem) = &provider.problem {
                    detail = detail.child(
                        h_flex()
                            .gap_2()
                            .child(div().id("provider-problem").test_support().aria_label(problem.clone()).flex_1().min_w_0().text_sm().text_color(theme.danger).child(problem.clone()))
                            .child(Button::new("provider-again").small().label("Ask Again").on_click(cx.listener(|this, _, window, cx| this.load(true, window, cx)))),
                    );
                } else if provider.models.is_empty() {
                    detail = detail.child(div().id("provider-no-models").test_support().aria_label("no models").text_sm().text_color(theme.muted_foreground).child(if provider.configured { "It has no models." } else { "Not set up: it has no models yet." }));
                } else {
                    if provider.models.len() > 20 {
                        detail = detail.child(Input::new(&self.filter).id("models-filter").small());
                    }
                    let wanted = self.filter.read(cx).value().to_lowercase();
                    let mut models = v_flex().id("models-list").max_h(px(220.)).overflow_y_scroll().border_1().border_color(theme.border).rounded_md();
                    for model in provider.models.iter().filter(|model| wanted.is_empty() || model.id.to_lowercase().contains(&wanted) || model.name.to_lowercase().contains(&wanted)) {
                        let used = seen.choice.as_ref().is_some_and(|choice| choice.provider == provider.id && choice.model == model.id);
                        let picked = self.model.as_deref() == Some(model.id.as_str());
                        let id = model.id.clone();
                        models = models.child(
                            h_flex()
                                .id(SharedString::from(format!("model-{}", model.id)))
                                .test_support()
                                .aria_label(format!("{}{}{}", model.id, if picked { " · picked" } else { "" }, if used { " · in use" } else { "" }))
                                .gap_2()
                                .px_2()
                                .py_1()
                                .cursor_pointer()
                                .when(picked, |row| row.bg(theme.accent))
                                .child(div().flex_1().min_w_0().truncate().child(model.name.clone()))
                                .child(div().text_xs().text_color(theme.muted_foreground).child(model.id.clone()))
                                .when(used, |row| row.child(div().text_xs().child("✓")))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.model = Some(id.clone());
                                    this.tried = None;
                                    cx.notify();
                                })),
                        );
                    }
                    detail = detail.child(models);
                    let picked = self.model.clone().filter(|model| provider.models.iter().any(|one| &one.id == model));
                    let used = picked.as_ref().is_some_and(|model| seen.choice.as_ref().is_some_and(|choice| choice.provider == provider.id && &choice.model == model));
                    let mut line = h_flex().gap_2().child(Button::new("model-try").small().label("Try It").disabled(picked.is_none() || self.busy.is_some()).on_click(cx.listener(|this, _, _, cx| this.try_model(cx))));
                    line = if used {
                        line.child(div().id("model-used").test_support().aria_label("The assistant uses this model").text_sm().text_color(theme.muted_foreground).child("The assistant uses this model"))
                    } else {
                        line.child(Button::new("model-use").small().primary().label("Use for the Assistant").disabled(picked.is_none() || self.busy.is_some()).on_click(cx.listener(|this, _, window, cx| this.use_model(window, cx))))
                    };
                    detail = detail.child(line);
                    if let Some((model, answer)) = self.tried.as_ref().filter(|(model, _)| Some(model) == picked.as_ref()) {
                        let said = format!("{model}: {} ({} ms)", answer.message, answer.ms);
                        detail = detail.child(div().id("model-tried").test_support().aria_label(format!("{} · {said}", if answer.ok { "ok" } else { "failed" })).text_sm().text_color(if answer.ok { theme.success } else { theme.danger }).child(said));
                    }
                }
            }
        }
        h_flex().id("models-page").size_full().items_start().child(list).child(div().id("models-detail").flex_1().min_w_0().h_full().overflow_y_scroll().p_4().child(detail))
    }
}
