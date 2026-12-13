//! The two pages of a node (Workstreams and Project Narrative): the line above each (what it holds, Ask the
//! Assistant…, Export…, Update), the address each opens at (what the user left: the version in focus, the taller
//! lanes, the list of chapters, the language), and what the page of workstreams asks of the application. The pages
//! show text of emails and attachments, which is not trusted: only what the tool listed for the page is acted on
//! (`pages::workstream_request` checked it), and what changes the tree is what Attachments does (a mark, History).

use crate::shell::{Hosted, HostedState, Shell, Written};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::{ActiveTheme as _, Disableable as _, Sizable as _, h_flex};
use gpui_kit::*;
use serde_json::{Value, json};
use std::collections::BTreeSet;
use std::path::Path;
use std::sync::Arc;
use worktrail_view::memory::ViewMemory;
use worktrail_view::models::*;
use worktrail_view::pages::WorkstreamRequest;
use worktrail_view::sheets::{AssistantPlacement, DetailTab};
use worktrail_view::threads::EmailThreads;
use worktrail_view::workspace::{STORY_LANGUAGE_KEY, STORY_NAV_KEY, Workspace};

/// What the assistant is asked from the page of workstreams.
pub const WORKSTREAMS_REQUEST: &str = "Find the workstreams of this case: name them, group what belongs together, and say what changed between the versions and where each stands.";

fn memory(cx: &App) -> ViewMemory<Arc<dyn worktrail_view::memory::Store>> {
    ViewMemory::new(cx.global::<crate::keys::Keys>().store())
}

/// The lanes made taller on a node's page, kept apart from the tree.
pub fn tall_key(node: &str) -> String {
    ViewMemory::<Arc<dyn worktrail_view::memory::Store>>::key("workstreams.tall", node)
}

/// What follows the `#` of the page of workstreams: the version in focus, the hidden ones drawn, the taller lanes.
pub fn workstreams_query(page: &WorkstreamPage, focus: Option<String>, hidden: bool, cx: &App) -> String {
    let streams: BTreeSet<&String> = page.stream_ids.iter().collect();
    let tall: Vec<String> = memory(cx).set(&tall_key(&page.node)).into_iter().filter(|id| streams.contains(id)).map(|id| id.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_').collect()).collect();
    let mut asked: Vec<String> = Vec::new();
    if let Some(focus) = focus.filter(|focus| focus.chars().all(|c| c.is_ascii_hexdigit())) {
        asked.push(format!("v={focus}"));
    }
    if hidden {
        asked.push("hidden=1".to_string());
    }
    if !tall.is_empty() {
        asked.push(format!("tall={}", tall.join(",")));
    }
    asked.join("&")
}

/// What follows the `#` of the narrative's page: the width of its list of chapters, whether it is closed, the
/// language it is read in.
pub fn story_query(cx: &App) -> String {
    let memory = memory(cx);
    let mut asked: Vec<String> = Vec::new();
    if let Some((width, closed)) = memory.text(STORY_NAV_KEY).as_deref().and_then(|kept| kept.split_once(':'))
        && let Ok(width) = width.parse::<u32>()
    {
        asked.push(format!("nav={width}"));
        if closed == "1" {
            asked.push("closed=1".to_string());
        }
    }
    if let Some(language) = memory.text(STORY_LANGUAGE_KEY).filter(|language| StoryPage::LANGUAGES.iter().any(|(code, _)| code == language)) {
        asked.push(format!("lang={language}"));
    }
    asked.join("&")
}

impl Shell {
    /// The page as it was written, when it is on screen.
    fn written(&self) -> Option<&Written> {
        self.page_written.as_ref()
    }

    /// What follows the `#` of the page last opened: for a test.
    pub fn page_query(&self) -> Option<String> {
        self.page_query.clone()
    }

    /// Writes the page again and opens it, on `focus` for the page of workstreams.
    pub(crate) fn rewrite_page(&mut self, focus: Option<String>, cx: &mut Context<Self>) {
        if let Some(Hosted { state: HostedState::Shown { page, .. }, .. }) = &self.hosted {
            page.web.update(cx, |web, _| web.hide());
        }
        self.hosted = None;
        self.page_focus = focus;
        cx.notify();
    }

    /// The assistant shown, with the page's request written in its input (not sent).
    fn ask_from_page(&mut self, request: String) {
        self.desk.assistant().set_draft(&request);
        if self.view.assistant_placement == AssistantPlacement::Hidden {
            self.run(|model| model.toggle_assistant());
        }
    }

    /// Writes the narrative as one HTML file at `file` (the save panel chose it) and shows it in the Finder.
    pub fn export_story_to(&mut self, file: String, reveal: bool, cx: &App) {
        let language = memory(cx).text(STORY_LANGUAGE_KEY);
        let left = self.left.clone();
        self.run(move |model| {
            if let Some(made) = model.export_story(&file, language.as_deref())
                && reveal
            {
                let open = model.show_in_finder(Some(&made.file));
                left.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).push((None, open));
            }
        });
    }

    fn export_story(&mut self, cx: &mut Context<Self>) {
        let title = self.view.detail.as_ref().map(|detail| detail.title.clone()).unwrap_or_default();
        let home = self.home.clone();
        let asked = cx.prompt_for_new_path(Path::new(&home), Some(&format!("{title} – Project Narrative.html")));
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(path))) = asked.await else { return };
            let file = path.to_string_lossy().into_owned();
            let _ = this.update(cx, |this, cx| this.export_story_to(file, true, cx));
        })
        .detach();
    }

    /// The line above a page.
    pub(crate) fn page_bar(&self, cx: &mut Context<Self>) -> Div {
        let theme = cx.theme().clone();
        let story = self.view.tab == DetailTab::Story;
        let (said, ask, writable) = match self.written() {
            Some(Written::Workstreams(page)) => (
                if page.saved.is_none() { "Lines found by comparing the documents. Ask the assistant to name and group them.".to_string() } else { format!("{} workstream(s) named by the assistant · {} versions", page.named, page.versions) },
                Some(WORKSTREAMS_REQUEST.to_string()),
                false,
            ),
            Some(Written::Story(page)) => (page.standing(), (page.coverage.emails > 0).then(|| page.request()), page.written),
            None => (String::new(), (!story).then(|| WORKSTREAMS_REQUEST.to_string()), false),
        };
        let busy = matches!(self.hosted.as_ref().map(|hosted| &hosted.state), None | Some(HostedState::Asking));
        let mut line = h_flex()
            .gap_2()
            .px_3()
            .py_1()
            .border_b_1()
            .border_color(theme.border)
            .child(div().id("page-standing").test_support().aria_label(said.clone()).flex_1().min_w_0().truncate().text_sm().text_color(theme.muted_foreground).child(said))
            .child(Button::new("page-ask").icon(gpui_kit::assets::IconName::Sparkles).ghost().small().label("Ask the Assistant…").tooltip("Opens the assistant with the request written; press Return to send it").disabled(ask.is_none()).on_click(cx.listener(move |this, _, _, _| {
                if let Some(request) = ask.clone() {
                    this.ask_from_page(request);
                }
            })));
        if story {
            line = line.child(Button::new("page-export").icon(gpui_kit::assets::IconName::ExternalLink).ghost().small().label("Export…").tooltip("Save the narrative as one HTML file to carry away: its links open the emails in Outlook on the web").disabled(!writable).on_click(cx.listener(|this, _, _, cx| this.export_story(cx))));
        }
        line.child(Button::new("page-update").icon(gpui_kit::assets::IconName::RefreshCw).ghost().small().label("Update").tooltip("Read the node's emails and documents again and write the page anew").disabled(busy).on_click(cx.listener(|this, _, _, cx| this.rewrite_page(None, cx))))
    }

    /// What the page of workstreams asked, once it was checked against what the page was written with.
    pub(crate) fn answer_workstreams(&mut self, request: WorkstreamRequest, cx: &mut Context<Self>) {
        let Some(Written::Workstreams(page)) = self.written() else { return };
        let page = page.clone();
        let left = self.left.clone();
        let tell = move |answer: Value| left.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).push((Some(answer), None));
        match request {
            WorkstreamRequest::Pictures { reply, asked } => self.run(move |model| {
                // Drawn by the tool beside the page, named to it by where they are from it.
                let folder = format!("{}/", Path::new(&page.file).parent().map(|folder| folder.to_string_lossy().into_owned()).unwrap_or_default());
                let (mut made, mut problem) = (Vec::new(), None);
                for (version, pages) in asked {
                    match model.workstream_pictures(&version, &pages) {
                        Ok(drawn) => made.extend(drawn.pictures.into_iter().filter_map(|picture| picture.file.and_then(|file| file.strip_prefix(&folder).map(str::to_string)).map(|src| json!({ "version": version, "page": picture.page, "src": src })))),
                        Err(error) => problem = Some(error.message),
                    }
                }
                let mut answer = json!({ "id": reply, "pictures": made });
                if let Some(problem) = problem {
                    answer["error"] = Value::String(problem);
                }
                tell(answer);
            }),
            // The page already drew them (or left them out); the application remembers the choice.
            WorkstreamRequest::ShowHidden(shown) => self.run(move |model| model.set_show_hidden(shown)),
            WorkstreamRequest::Tall(kept) => {
                let kept: BTreeSet<String> = kept.into_iter().collect();
                let _ = memory(cx).save_set(&kept, &tall_key(&page.node));
            }
            WorkstreamRequest::Hide { reply, ids, hidden } => self.run(move |model| {
                let done = ids.is_some_and(|ids| model.hide_workstreams(&ids, hidden));
                tell(json!({ "id": reply, "ok": done }));
            }),
            WorkstreamRequest::Mark { files, document, version } => self.act_on_page(version, move |model| {
                for file in &files {
                    model.mark_attachment(file, document);
                }
            }),
            WorkstreamRequest::Archive { files, version } => self.act_on_page(version, move |model| {
                for file in &files {
                    model.archive_attachment(file, true);
                }
            }),
            WorkstreamRequest::Unarchive { files, version } => self.act_on_page(version, move |model| {
                for file in &files {
                    model.archive_attachment(file, false);
                }
            }),
            // Asked by the page (a right-click on it, the keyboard in the page's engine view): the system's alert,
            // which answers Return and Escape whatever holds the keyboard.
            WorkstreamRequest::ConfirmArchive { files, versions, name, version } => {
                let Some(handle) = crate::owned::main(&self.model.id, cx) else { return };
                let yes = if files.len() == 1 { "Move 1 File to History".to_string() } else { format!("Move {} Files to History", files.len()) };
                let detail = "History only shows them apart, in Attachments: every file stays with its email and nothing is deleted. Files marked as documents stay in view.";
                let Ok(answer) = handle.update(cx, |_, window, cx| window.prompt(PromptLevel::Info, &format!("Move the {versions} earlier version(s) of “{name}” to History?"), Some(detail), &[yes.as_str(), "Cancel"], cx)) else { return };
                cx.spawn(async move |this, cx| {
                    if answer.await == Ok(0) {
                        let _ = this.update(cx, |this, _| {
                            this.act_on_page(version, move |model| {
                                for file in &files {
                                    model.archive_attachment(file, true);
                                }
                            })
                        });
                    }
                })
                .detach();
            }
            WorkstreamRequest::OpenFile(file) => {
                let left = self.left.clone();
                self.run(move |model| {
                    let open = model.open_file(Some(&file));
                    left.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).push((None, open));
                });
            }
            WorkstreamRequest::ShowEmail(id) => {
                if let Some(Hosted { state: HostedState::Shown { page, .. }, .. }) = &self.hosted {
                    page.web.update(cx, |web, _| web.hide());
                }
                self.run(move |model| model.reveal_email(&id));
            }
            WorkstreamRequest::Nothing => {}
        }
    }

    /// Does what changes the tree, then writes the page again, open on the version it was about.
    pub(crate) fn act_on_page(&mut self, version: Option<String>, change: impl FnOnce(&Arc<Workspace>) + Send + 'static) {
        self.later(move |model| {
            change(model);
            Box::new(move |this: &mut Shell, cx: &mut Context<Shell>| this.rewrite_page(version, cx))
        });
    }

    /// Above an email the narrative's page asked for: the conversation it is in (‹ i of n ›) and the way to it among
    /// the emails.
    pub(crate) fn story_nav(&self, cx: &mut Context<Self>) -> Option<Div> {
        let id = self.view.story_email.clone()?;
        if self.view.tab != DetailTab::Story {
            return None;
        }
        let theme = cx.theme().clone();
        let place = EmailThreads::conversation(&id, &self.view.emails);
        let mut line = h_flex().gap_2().px_3().py_1().border_b_1().border_color(theme.border);
        if let Some(place) = place.filter(|place| place.messages.len() > 1) {
            let step = |by: isize| place.index.checked_add_signed(by).and_then(|at| place.messages.get(at)).map(|email| email.id());
            let (earlier, later) = (step(-1), step(1));
            let said = format!("{} of {}", place.index + 1, place.messages.len());
            line = line
                .child(Button::new("story-earlier").ghost().small().label("‹ Earlier Message").disabled(earlier.is_none()).on_click(cx.listener(move |this, _, _, _| this.story_go(earlier.clone()))))
                .child(div().id("story-place").test_support().aria_label(said.clone()).text_sm().text_color(theme.muted_foreground).child(said))
                .child(Button::new("story-later").ghost().small().label("Later Message ›").disabled(later.is_none()).on_click(cx.listener(move |this, _, _, _| this.story_go(later.clone()))));
        }
        Some(line.child(div().flex_1()).child(Button::new("story-among").ghost().small().label("Show Among the Emails").on_click(cx.listener(move |this, _, _, cx| {
            let id = id.clone();
            this.shown = None;
            this.run(move |model| {
                model.close_story_email();
                model.reveal_email(&id);
            });
            cx.notify();
        }))))
    }

    /// Another message of the conversation, over the narrative.
    pub(crate) fn story_go(&mut self, to: Option<String>) {
        if let Some(to) = to {
            self.run(move |model| model.show_story_email(&to));
        }
    }

    /// ← and → over the narrative's email; Escape closes it. False: the key is not the overlay's.
    pub(crate) fn story_key(&mut self, key: &str) -> bool {
        let Some(id) = self.view.story_email.clone().filter(|_| self.view.tab == DetailTab::Story) else { return false };
        match key {
            "escape" => {
                self.shown = None;
                self.shown_email = None;
                self.run(|model| model.close_story_email());
            }
            "left" | "right" => {
                let Some(place) = EmailThreads::conversation(&id, &self.view.emails) else { return true };
                let at = if key == "left" { place.index.checked_sub(1) } else { Some(place.index + 1) };
                self.story_go(at.and_then(|at| place.messages.get(at)).map(|email| email.id()));
            }
            _ => return false,
        }
        true
    }
}
