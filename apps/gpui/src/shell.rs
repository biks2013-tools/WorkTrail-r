//! A main window: the Project Explorer on the left, the selected node on the right. It draws the snapshot of its
//! `Workspace` (worktrail-view) and asks it for everything; the window's work runs on its own worker thread, so the
//! window never waits for a command.

use crate::lists::{ListCopy, ListDelete, ListDown, ListLeft, ListOpen, ListPaste, ListRight, ListUp};
use gpui_kit::component::button::*;
use gpui_kit::component::input::*;
use gpui_kit::component::input::InputEvent;
use gpui_kit::component::menu::{ContextMenuExt as _, DropdownMenu as _};
use gpui_kit::component::spinner::Spinner;
use gpui_kit::assets::IconName;
use gpui_kit::component::{h_resizable, resizable_panel, ActiveTheme as _, Disableable as _, Selectable as _, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use worktrail_view::sheets::AssistantPlacement;
use std::sync::{Arc, Mutex};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;
use worktrail_view::desk::Desk;
use crate::forms::Local;

/// The button that closes a pane or opens it again (upstream's `SplitPanes.fold`): a small chevron in a rounded frame,
/// pointing to where the pane goes or comes from.
fn fold_button(id: &'static str, said: &'static str, closed: bool, on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static, cx: &App) -> AnyElement {
    let theme = cx.theme();
    div()
        .id(id)
        .on_click(on_click)
        .test_support()
        .aria_label(said)
        .w(px(16.))
        .h(px(22.))
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(5.))
        .border_1()
        .border_color(theme.border)
        .bg(theme.background)
        .text_color(theme.muted_foreground)
        .cursor_pointer()
        .tooltip(move |window, cx| gpui_kit::component::tooltip::Tooltip::new(said).build(window, cx))
        .child(crate::icons::icon(if closed { IconName::ChevronRight } else { IconName::ChevronLeft }).xsmall())
        .into_any_element()
}

/// The room left at the left of what is beside a list for the button that closes the list (`Shell::beside_list`).
pub(crate) const FOLD_ROOM: f32 = 18.;
use worktrail_view::explorer::{VisibleRow, all_nodes};
use worktrail_view::format::{self, FormatLocale};
use worktrail_view::email_text::{EmailLinks, EmailMeeting};
use worktrail_view::memory::{Store as _, StoredValue};
use worktrail_view::markup::{EmailBody, NoteEntry};
use crate::page::Page;
use worktrail_view::models::*;
use worktrail_view::pages::{self, StoryRequest, WorkstreamRequest};
use worktrail_view::sheets::*;
use worktrail_view::text_content::TextContent;
use worktrail_view::worker::Worker;
use worktrail_view::workspace::{Open, View, Watcher, Workspace};

actions!(worktrail, [UpdateTree, NewWindow, Quit, ToggleHidden, Confirm, Cancel, RowUp, RowDown, RowLeft, RowRight, RenameSelected, NewNode, Refresh]);

/// Something asked of a node from its menu: the node by its id, and what.
#[derive(Clone, PartialEq, Debug, Action)]
#[action(namespace = worktrail, no_json)]
pub struct NodeDo {
    pub id: SharedString,
    pub what: SharedString,
}

/// Something asked of a row of a list from its menu: the list ("document"), the row by what it is (a file's path,
/// an email's node and key, a recording's node and folder, a node's id: never its place, which can change while the menu is open), and
/// what.
#[derive(Clone, PartialEq, Debug, Action)]
#[action(namespace = worktrail, no_json)]
pub struct RowDo {
    pub row: SharedString,
    pub key: SharedString,
    pub what: SharedString,
}


/// A node's row while it is dragged among the nodes beside it: its place in the list and its title.
#[derive(Clone)]
struct DraggedNode {
    ix: usize,
    title: String,
}

impl Render for DraggedNode {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        div().px_2().py_1().rounded_md().bg(theme.accent).text_color(theme.accent_foreground).text_sm().child(self.title.clone())
    }
}

/// Told by the window's model, on whatever thread it works, that there is something new to draw.
struct Flag(Arc<AtomicBool>);

impl Watcher for Flag {
    fn changed(&self) {
        self.0.store(true, Ordering::SeqCst);
    }
}

/// What the right side of a tab shows of the item the user chose.
#[derive(Clone)]
pub enum Shown {
    Loading(String),
    /// `plain`: drawn in the text font, not the fixed one (a file of prose, by its name).
    Text { title: String, content: Arc<TextContent>, plain: bool },
    /// A picture and its width over its height.
    Picture { title: String, path: PathBuf, ratio: f32 },
    /// The pages of a document as pictures, each with its width over its height.
    Pages { title: String, pages: Vec<(PathBuf, f32)> },
    /// A kind this window does not draw: the system's own program opens it.
    Other { title: String, path: String },
    Problem { title: String, message: String },
    /// An HTML file: shown as a page (in the guarded view) or as its source.
    Html { title: String, path: String, source: Arc<TextContent> },
    /// A paged document (Word, PowerPoint…) whose pages could not be drawn: why, and the system's program opens it.
    Unpaged { title: String, path: String, message: String },
}

impl Shown {
    pub fn title(&self) -> &str {
        match self {
            Shown::Loading(title) | Shown::Text { title, .. } | Shown::Picture { title, .. } | Shown::Pages { title, .. } | Shown::Other { title, .. } | Shown::Problem { title, .. } | Shown::Html { title, .. } | Shown::Unpaged { title, .. } => title,
        }
    }
}

enum Asked {
    Story(StoryRequest),
    Workstreams(WorkstreamRequest),
}

/// A question that waits for the user's yes or no. Return approves, Escape refuses: every confirmation of the
/// application answers to the keyboard.
#[derive(Clone, PartialEq)]
#[allow(clippy::large_enum_variant)]
pub(crate) enum Question {
    /// Files and folders of the node, to the trash.
    Files(Vec<CaseFile>),
    /// A folder of documents, to be removed (what is in it goes to the folder above).
    Folder(DocumentFolder),
    Remove(TreeItem),
    SyncedRoot(PendingRoot),
    /// Folders chosen for project collections of which some are synced.
    SyncedTop(worktrail_view::sheets::PendingTop),
    Trash(TrashRequest),
    /// A linked recording, to be moved into its node's folder.
    Recording(LinkedMeeting),
}

/// The page a tab shows, and what it was written with: a request of the page is checked against it.
#[derive(Clone)]
pub(crate) enum Written {
    Story(StoryPage),
    Workstreams(WorkstreamPage),
}

/// The page of the tab on screen. `key` is the node and the tab it belongs to.
pub(crate) struct Hosted {
    pub(crate) key: String,
    pub(crate) state: HostedState,
}

#[allow(clippy::large_enum_variant)]
pub(crate) enum HostedState {
    Asking,
    Shown { page: Page },
    Problem(String),
}

/// What the window's work left for the window to do: an answer for the page, something to open.
pub(crate) type Left = Arc<Mutex<Vec<(Option<serde_json::Value>, Option<Open>)>>>;

/// What the window's work left for the window itself to do when it has ended (a sheet to put up with what a
/// command answered).
pub(crate) type After = Box<dyn FnOnce(&mut Shell, &mut Context<Shell>) + Send>;

/// Where the preferences keep that the header of a node is one line.
const HEADER_COMPACT_KEY: &str = "detail.header.compact";
/// Where the preferences keep the node a window was on, by the window's id.
const SELECTION_KEY: &str = "view.selection";

/// Where the preferences keep that the Project Explorer is put away.
const EXPLORER_HIDDEN_KEY: &str = "view.explorer.hidden";

pub struct Shell {
    pub(crate) form: Option<crate::forms::Form>,
    /// A name the window asks for by itself, and a question it asks by itself (the model has neither).
    pub(crate) local: Option<crate::forms::Local>,
    pub(crate) asking: Option<Question>,
    /// What the lists of the tabs have chosen and remember.
    pub(crate) lists: crate::lists::Lists,
    /// The fields of the header and of the search, and the node the header's fields were filled for.
    pub(crate) status: Entity<InputState>,
    pub(crate) tag: Entity<InputState>,
    pub(crate) search: Entity<InputState>,
    pub(crate) header_of: Option<(String, Option<String>)>,
    pub(crate) _heard: Vec<Subscription>,
    pub(crate) hosted: Option<Hosted>,
    pub(crate) left: Left,
    /// The version the page of workstreams opens on: the one acted on, or the one asked for from the narrative.
    pub(crate) page_focus: Option<String>,
    /// What the page on screen was written with, also when the engine could not show it: what it asks is checked
    /// against it.
    pub(crate) page_written: Option<Written>,
    /// The last answer told to a page: for a test, which has no page to read it.
    pub last_reply: Option<serde_json::Value>,
    /// What follows the `#` of the page last opened.
    pub(crate) page_query: Option<String>,
    /// The earlier messages an email quotes are shown under it.
    /// The emails whose quoted messages are shown, by id.
    pub(crate) quotes_shown: HashSet<String>,
    /// The texts of the messages of the conversation in the reader, by their file, read away from the window's thread.
    pub(crate) bodies: Arc<Mutex<HashMap<String, Arc<String>>>>,
    pub(crate) bodies_asked: Arc<Mutex<HashSet<String>>>,
    /// An HTML file is shown as its source, not as a page.
    pub(crate) html_source: bool,
    /// The Markdown file shown: its pieces and the list that draws them where they are seen.
    /// The Project Explorer's width (240 … 460), kept in the preferences.
    pub(crate) explorer_width: f32,
    /// A row to choose in the list in view once it is there (a document just made).
    pub(crate) choose_soon: Arc<Mutex<Option<String>>>,
    pub(crate) markdown_list: Option<(String, ListState, Arc<Vec<SharedString>>)>,
    /// The system's alert about an address a page went to is open.
    address_asked: bool,
    /// The page whose addresses the user refused: it asks nothing more while it is shown.
    addresses_refused: Option<String>,
    /// What the assistant was last told is in view in Documents or Files.
    told_viewing: Option<worktrail_view::document_view::DocumentView>,
    /// The page of an HTML file shown in the viewer: the file, whether its scripts run, and the guarded view.
    pub(crate) viewer_page: Option<(String, bool, Page)>,
    after: Arc<Mutex<Vec<After>>>,
    /// The header of a node is one line (for every node; kept in the preferences).
    pub(crate) header_compact: bool,
    /// The window's title as it was last set.
    titled: String,
    pub(crate) desk: Arc<Desk>,
    pub(crate) model: Arc<Workspace>,
    pub(crate) worker: Arc<Worker>,
    pub(crate) home: String,
    pub(crate) view: View,
    pub(crate) rows: Vec<VisibleRow>,
    pub(crate) dirty: Arc<AtomicBool>,
    /// The file being shown or read, and the row it was chosen from: two rows can have one title.
    pub(crate) shown_file: Option<String>,
    pub(crate) shown_row: Option<String>,
    pub(crate) was_asking: bool,
    pub(crate) explorer_focus: FocusHandle,
    /// The Project Explorer is put away (the node has the whole window). Kept in the preferences.
    explorer_hidden: bool,
    /// The keys of the node's side (its tabs and lists), and where the keys were before a question or a sheet.
    pub(crate) detail_focus: FocusHandle,
    pub(crate) before: Option<FocusHandle>,
    pub(crate) form_before: Option<FocusHandle>,
    /// The email whose card stands above its text, by its node and key (a node lists the emails of the nodes under
    /// it too, and one message can be saved in two).
    pub(crate) shown_email: Option<String>,
    pub(crate) note: Entity<TextareaState>,
    pub(crate) shown: Option<Shown>,
    pub(crate) pages_scroll: ScrollHandle,
    pub(crate) page_in_view: usize,
    pub(crate) _poll: Task<()>,
    /// The assistant's pane in this window's side panel, made when it is first shown there.
    pub(crate) assistant: Option<Entity<crate::assistant::AssistantPane>>,
    /// What the assistant had told when the window last looked (for the marks of tasks in the tree).
    assistant_seen: u64,
}

const PICTURES: [&str; 8] = ["png", "jpg", "jpeg", "gif", "webp", "bmp", "tiff", "ico"];

/// Kinds drawn as pages through LibreOffice (`DocumentView.paged` of the Swift app), or opened by the system's
/// program when the user chose that ("Quick Look").
pub(crate) const PAGED: [&str; 9] = ["docx", "doc", "odt", "rtf", "pptx", "ppt", "odp", "key", "pages"];

/// Kept in the preferences: the Project Explorer's width.
pub const EXPLORER_WIDTH_KEY: &str = "view.explorer.width";

/// What is dragged when the Project Explorer's edge is.
#[derive(Clone)]
pub struct ExplorerEdge;

impl Render for ExplorerEdge {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
    }
}

/// Kept in the preferences: the paged kinds are opened by the system's program, not drawn as pages.
pub const QUICK_LOOK_KEY: &str = "documents.quickLook";
/// Kept in the preferences: the scripts of an HTML file run (on unless turned off).
pub const SCRIPTS_KEY: &str = "view.html.scripts";

fn extension(name: &str) -> String {
    Path::new(name).extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default()
}

impl Shell {
    pub fn new(desk: Arc<Desk>, id: &str, home: String, window: &mut Window, cx: &mut Context<Self>) -> Shell {
        let model = desk.model(id);
        let dirty = Arc::new(AtomicBool::new(true));
        model.watch(Arc::new(Flag(dirty.clone())));
        desk.appeared(id);
        crate::owned::main_appeared(id, window.window_handle(), cx);
        {
            let gone = id.to_string();
            cx.on_release(move |_, cx| crate::owned::main_gone(&gone, cx)).detach();
            cx.observe_window_bounds(window, |_, window, cx| {
                let store = cx.global::<crate::keys::Keys>().store.clone();
                crate::owned::keep(crate::owned::MAIN, &store, window, cx);
            })
            .detach();
        }
        let worker = Arc::new(Worker::new(id));
        {
            let model = model.clone();
            // The node the window was on when it was last used, if the tree still has it and the window was not
            // opened on a node.
            let was = worktrail_view::memory::ViewMemory::new(cx.global::<crate::keys::Keys>().store.clone()).text(&format!("{SELECTION_KEY}.{id}"));
            worker.run(move || {
                model.start();
                if let Some(was) = was
                    && model.view().selection.is_none()
                    && all_nodes(&model.view().roots).iter().any(|node| node.id == was)
                {
                    model.select(Some(&was));
                }
            });
        }
        let flag = dirty.clone();
        let poll = cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(Duration::from_millis(30)).await;
                let news = flag.swap(false, Ordering::SeqCst);
                let alive = this.update(cx, |this, cx| {
                    if news {
                        this.take(cx);
                    }
                    this.tick(cx);
                });
                if alive.is_err() {
                    break;
                }
            }
        });
        // Several lines, as the Swift app's editor; ⌘Return adds it.
        let note = cx.new(|cx| TextareaState::new(window, cx).auto_grow(3, 10).placeholder("A note about this node…"));
        let status = cx.new(|cx| InputState::new(window, cx).placeholder("Status"));
        let tag = cx.new(|cx| InputState::new(window, cx).placeholder("Add tag"));
        let search = cx.new(|cx| InputState::new(window, cx).placeholder("Search the tree"));
        let heard = vec![
            // ⌘Return in the note's editor adds the note (Return makes a new line).
            cx.subscribe_in(&note, window, |this: &mut Shell, _, event: &InputEvent, window, cx| {
                if matches!(event, InputEvent::PressEnter { secondary: true, .. }) {
                    this.add_note(window, cx);
                }
            }),
            // Return in the status field keeps it; an empty one takes the status away.
            cx.subscribe_in(&status, window, |this: &mut Shell, field, event: &InputEvent, _, cx| {
                if matches!(event, InputEvent::PressEnter { .. }) {
                    let text = field.read(cx).value().trim().to_string();
                    this.run(move |model| {
                        model.set_node(&["--status".to_string(), text]);
                    });
                }
            }),
            cx.subscribe_in(&tag, window, |this: &mut Shell, field, event: &InputEvent, window, cx| {
                if matches!(event, InputEvent::PressEnter { .. }) {
                    let text = field.read(cx).value().trim().to_string();
                    if !text.is_empty() {
                        field.update(cx, |field, cx| field.set_value("", window, cx));
                        this.run(move |model| {
                            model.set_node(&["--tag".to_string(), text]);
                        });
                    }
                }
            }),
            cx.subscribe_in(&search, window, |this: &mut Shell, field, event: &InputEvent, _, cx| {
                // Emptying the field drops what was found.
                if matches!(event, InputEvent::Change) && field.read(cx).value().is_empty() && this.view.hits.is_some() {
                    this.run(|model| {
                        model.set_search("", false);
                        model.run_search();
                    });
                }
                if matches!(event, InputEvent::PressEnter { .. }) {
                    // "Also in meeting transcripts" stays as the user left it.
                    let (text, deep) = (field.read(cx).value().to_string(), this.view.search_transcripts);
                    this.run(move |model| {
                        model.set_search(&text, deep);
                        model.run_search();
                    });
                }
            }),
        ];
        let explorer_focus = cx.focus_handle();
        window.focus(&explorer_focus, cx);
        let view = model.view();
        let rows = model.visible_rows();
        let explorer_hidden = worktrail_view::memory::ViewMemory::new(cx.global::<crate::keys::Keys>().store.clone()).flag(EXPLORER_HIDDEN_KEY);
        let header_compact = worktrail_view::memory::ViewMemory::new(cx.global::<crate::keys::Keys>().store.clone()).flag(HEADER_COMPACT_KEY);
        Shell { choose_soon: Arc::default(), explorer_width: cx.global::<crate::keys::Keys>().store().number(EXPLORER_WIDTH_KEY).map_or(300., |width| (width as f32).clamp(240., 460.)), markdown_list: None, addresses_refused: None, address_asked: false, told_viewing: None, html_source: false, viewer_page: None, quotes_shown: HashSet::new(), bodies: Arc::default(), bodies_asked: Arc::default(), page_query: None, page_written: None, last_reply: None, page_focus: None, assistant: None, assistant_seen: 0, header_compact, after: Arc::default(), titled: String::new(), explorer_hidden, local: None, asking: None, lists: Default::default(), detail_focus: cx.focus_handle(), before: None, form_before: None, shown_email: None, form: None, status, tag, search, header_of: None, _heard: heard, shown_file: None, shown_row: None, was_asking: false, hosted: None, left: Left::default(), desk, model, worker, home, view, rows, dirty, explorer_focus, note, shown: None, pages_scroll: ScrollHandle::new(), page_in_view: 0, _poll: poll }
    }

    pub fn model(&self) -> &Arc<Workspace> {
        &self.model
    }

    /// Waits for the window's work to end and takes what it left: for a test, which has no clock to wait on.
    pub fn settle(&mut self, cx: &mut Context<Self>) {
        self.worker.idle();
        self.dirty.store(false, Ordering::SeqCst);
        self.take(cx);
        self.tick(cx);
    }

    /// The two panes of the tab on screen: their names and widths as the Swift app's (`SplitPanes`).
    pub(crate) fn split(&self) -> worktrail_view::split_memory::SplitPanes {
        use worktrail_view::split_memory::SplitPanes;
        match self.view.tab {
            DetailTab::Documents => SplitPanes::new("split.documents", 280., 200., 320., true),
            DetailTab::Files => SplitPanes::new("split.files", 520., 300., 300., true),
            DetailTab::Emails => SplitPanes::new("split.emails", 340., 240., 360., true),
            tab => SplitPanes::new(&format!("split.{}", tab.id()), 380., 240., 320., true),
        }
    }

    /// Tells the assistant what is in view in Documents or Files: the file, and the page or the part of its text;
    /// nothing once the viewer is left.
    fn sync_viewing(&mut self) {
        use worktrail_view::document_view::{DocumentView, Place};
        let tab = match self.view.tab {
            DetailTab::Documents => Some("documents"),
            DetailTab::Files => Some("files"),
            _ => None,
        };
        let now = match (tab, &self.shown, &self.shown_file) {
            (Some(tab), Some(shown), Some(file)) if !matches!(shown, Shown::Loading(_)) => {
                let unit = if ["pptx", "ppt", "odp", "key"].contains(&extension(file).as_str()) { "slide" } else { "page" };
                let place = match shown {
                    Shown::Pages { pages, .. } => Place::page_with_unit(self.page_in_view.max(1) as i64, pages.len() as i64, "", unit),
                    Shown::Text { content, .. } => Place::Part { from: 0., to: 1., text: DocumentView::part(&content.text, 0., 1.) },
                    _ => Place::Unknown,
                };
                Some(DocumentView::new(tab, shown.title(), file.clone(), place))
            }
            _ => None,
        };
        if now != self.told_viewing {
            self.told_viewing = now.clone();
            self.run(move |model| model.set_viewing(now));
        }
    }

    /// The assistant where the window's placement puts it: its own window opened or closed; the windows it asked
    /// for opened (by the first main window that looks); the tree's marks drawn again when a task changed.
    pub(crate) fn sync_assistant(&mut self, cx: &mut Context<Self>) {
        let owner = self.model.id.clone();
        let own = crate::assistant::of(&owner, cx).is_some();
        match self.view.assistant_placement {
            AssistantPlacement::Window if !own => crate::assistant::open_window(self.desk.clone(), owner, cx),
            AssistantPlacement::Window => {}
            _ if own => crate::assistant::close_window(&owner, cx),
            _ => {}
        }
        for id in self.desk.take_wanted() {
            open_main(self.desk.clone(), id, self.home.clone(), cx);
        }
        let edition = self.desk.assistant().edition();
        if edition != self.assistant_seen {
            self.assistant_seen = edition;
            cx.notify();
        }
    }

    /// What the menus depend on, of this window.
    pub fn menu_state(&self, cx: &App) -> worktrail_view::menus::MenuState {
        use worktrail_view::menus::{AssistantState, MenuState, SelectedNode};
        let view = &self.view;
        let unready = view.config_error.is_some() || view.needs_init;
        let item = self.model.selected_item();
        let selected = item.map(|item| SelectedNode {
            title: item.title.clone(),
            external: item.is_external(),
            archived: item.is_archived(),
            hidden: item.is_hidden(),
            collection: view.roots.iter().any(|root| root.id == item.id),
            can_move_up: self.model.can_move(&item, -1),
            can_move_down: self.model.can_move(&item, 1),
        });
        let shown = self.view.assistant_placement != AssistantPlacement::Hidden && self.desk.assistant_owner().as_deref() == Some(self.model.id.as_str());
        let assistant = shown.then(|| {
            let seen = self.desk.assistant().snapshot();
            AssistantState { ready: matches!(seen.status, worktrail_view::assistant::talks::Status::Ready), running: seen.talk.running }
        });
        let _ = cx;
        MenuState {
            unready,
            needs_root: view.needs_root.is_some(),
            config_error: view.config_error.is_some(),
            selected,
            searching: view.hits.is_some(),
            show_hidden: self.model.show_hidden(),
            include_subnodes: view.include_subnodes,
            assistant_in_window: view.assistant_placement == AssistantPlacement::Window,
            assistant_in_panel: view.assistant_placement == AssistantPlacement::Panel,
            assistant,
        }
    }

    /// The pane of the side panel, made the first time it is shown.
    fn assistant_pane(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Entity<crate::assistant::AssistantPane> {
        if let Some(pane) = &self.assistant {
            return pane.clone();
        }
        let (desk, owner) = (self.desk.clone(), self.model.id.clone());
        let pane = cx.new(|cx| crate::assistant::AssistantPane::new(desk, &owner, false, window, cx));
        self.assistant = Some(pane.clone());
        pane
    }

    /// The pane that shows the assistant for this window: the side panel's or its own window's.
    pub(crate) fn shown_pane(&self, cx: &App) -> Option<Entity<crate::assistant::AssistantPane>> {
        match self.view.assistant_placement {
            AssistantPlacement::Panel => self.assistant.clone(),
            AssistantPlacement::Window => crate::assistant::of(&self.model.id, cx).map(|(_, pane)| pane),
            AssistantPlacement::Hidden => None,
        }
    }

    /// A menu's command for the assistant's pane: the assistant is shown first when it is hidden.
    fn pane_do(&mut self, act: impl FnOnce(&mut crate::assistant::AssistantPane, &mut Context<crate::assistant::AssistantPane>) + 'static, cx: &mut Context<Self>) {
        if self.view.assistant_placement == AssistantPlacement::Hidden {
            self.run(|model| model.set_assistant_placement(AssistantPlacement::Panel));
        }
        let waiting = Rc::new(RefCell::new(Some(act)));
        cx.spawn(async move |this, cx| {
            // The panel's pane is made when the window is next drawn.
            for _ in 0..50 {
                let pane = this.update(cx, |this, cx| this.shown_pane(cx)).ok().flatten();
                if let Some(pane) = pane {
                    if let Some(act) = waiting.borrow_mut().take() {
                        pane.update(cx, |pane, cx| act(pane, cx));
                    }
                    return;
                }
                cx.background_executor().timer(Duration::from_millis(30)).await;
            }
        })
        .detach();
    }

    /// Whether a row asked for from elsewhere still waits to be brought into view: for a test.
    pub fn revealing(&self) -> bool {
        self.lists.reveal.is_some()
    }

    /// What is written in the note's editor, and whether it has the keys: for a test (a text area has no id to find).
    pub fn note_text(&self, cx: &App) -> String {
        self.note.read(cx).value().to_string()
    }

    pub fn note_focused(&self, window: &Window, cx: &App) -> bool {
        self.note.read(cx).focus_handle(cx).is_focused(window)
    }

    /// The desk the window is on: for a test, which plays the assistant's program.
    pub fn desk_for_test(&self) -> &Arc<Desk> {
        &self.desk
    }

    /// The assistant's pane that shows for this window, if any: for a test.
    /// Two things the lists keep in the preferences, for the tests: the documents' History open, the meetings
    /// newest first.
    pub fn kept_for_test(&self) -> (bool, bool) {
        (self.lists.documents_history, self.lists.meetings_newest)
    }

    pub fn pane_for_test(&self, cx: &App) -> Option<Entity<crate::assistant::AssistantPane>> {
        self.shown_pane(cx)
    }

    /// The rows of the list in view that can be chosen, top to bottom, by their keys; and the ones that are chosen.
    pub fn listed(&self) -> Vec<String> {
        self.lists.listed.borrow().to_vec()
    }

    pub fn chosen(&self) -> Vec<String> {
        self.lists.chosen.clone()
    }

    pub fn shown(&self) -> Option<&Shown> {
        self.shown.as_ref()
    }

    /// The model's work never runs on the window's thread.
    pub(crate) fn run(&self, work: impl FnOnce(&Arc<Workspace>) + Send + 'static) {
        let model = self.model.clone();
        self.worker.run(move || work(&model));
    }



    /// Return or Escape with the keys in the side panel's assistant: its question takes them; otherwise they go on.
    fn pane_key(&mut self, yes: bool, window: &mut Window, cx: &mut Context<Self>) {
        // The message of a failure: Return or Escape puts it away (the Swift's alert, "OK").
        if self.view.error_message.is_some() {
            self.model.dismiss_error();
            return;
        }
        if !yes && self.story_key("escape") {
            cx.notify();
            return;
        }
        let pane = self.assistant.clone().filter(|pane| self.view.assistant_placement == AssistantPlacement::Panel && pane.read(cx).has_keys(window));
        if !pane.is_some_and(|pane| pane.update(cx, |pane, cx| pane.took_key(yes, cx))) {
            cx.propagate();
        }
    }

    /// ← and → over the narrative's email, unless a text field has the keys.
    fn story_arrow(&mut self, key: &str, window: &Window, cx: &mut Context<Self>) -> bool {
        let field = self.search.read(cx).focus_handle(cx).is_focused(window) || self.note.read(cx).focus_handle(cx).is_focused(window);
        !field && self.story_key(key)
    }

    /// Opens the Add Emails window of this window on the node in view.
    pub(crate) fn add_emails(&mut self, cx: &mut Context<Self>) {
        if let Some(target) = self.model.selected_item() {
            crate::addemail::open(self.desk.clone(), self.model.id.clone(), target, cx);
        }
    }

    /// Work for the worker that leaves the window something to do when it has ended.
    pub(crate) fn later(&self, work: impl FnOnce(&Arc<Workspace>) -> After + Send + 'static) {
        let (after, dirty) = (self.after.clone(), self.dirty.clone());
        self.run(move |model| {
            let then = work(model);
            after.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).push(then);
            dirty.store(true, Ordering::SeqCst);
        });
    }

    /// What the window is named: the node it shows and the folder of the tree.
    pub fn window_title(&self) -> String {
        let node = self.view.detail.as_ref().map_or("WorkTrail", |detail| detail.title.as_str());
        if self.view.root_path.is_empty() { node.to_string() } else { format!("{node} — {}", self.view.root_path) }
    }

    /// Takes the model's new snapshot. What was shown of a node the user left goes with it.
    fn take(&mut self, cx: &mut Context<Self>) {
        let waiting: Vec<After> = std::mem::take(&mut *self.after.lock().unwrap_or_else(|poisoned| poisoned.into_inner()));
        for then in waiting {
            then(self, cx);
        }
        let before = self.view.selection.clone();
        let email = self.view.story_email.clone();
        self.view = self.model.view();
        self.rows = self.model.visible_rows();
        if self.view.selection != before {
            self.shown = None;
            let _ = worktrail_view::memory::ViewMemory::new(cx.global::<crate::keys::Keys>().store.clone()).save_text(self.view.selection.as_deref(), &format!("{SELECTION_KEY}.{}", self.model.id));
        }
        // An email the narrative's page asked for is shown in the page's place; the page keeps where it was.
        if self.view.story_email != email {
            let chosen = self.view.story_email.as_ref().and_then(|id| self.view.emails.iter().find(|email| &format!("{}|{}", email.node, email.key) == id)).map(|email| (email.subject.clone(), Path::new(&email.folder).join(&email.body).to_string_lossy().into_owned()));
            match chosen {
                Some((title, body)) => {
                    self.show_file(title, body, cx);
                    // Its card above it, as in Emails.
                    self.shown_email = self.view.story_email.clone();
                }
                None if self.view.story_email.is_some() => {
                    self.shown_email = None;
                    self.shown = Some(Shown::Problem { title: "No such email".to_string(), message: "Press Update on the narrative to read the node's emails again.".to_string() });
                }
                None => self.shown = None,
            }
        }
        cx.notify();
    }

    /// The page's turn: it is loaded when its guards are in place, what it said is read and checked, and what the
    /// window's work answered is told to it.
    fn tick(&mut self, cx: &mut Context<Self>) {
        let left: Vec<_> = std::mem::take(&mut *self.left.lock().unwrap_or_else(|poisoned| poisoned.into_inner()));
        let mut gone = Vec::new();
        if let Some((_, _, page)) = &mut self.viewer_page {
            let before = (page.loaded, page.problem.is_some());
            page.tick(cx);
            if before != (page.loaded, page.problem.is_some()) {
                cx.notify();
            }
            while page.said.try_recv().is_ok() {}
            while let Ok(address) = page.gone.try_recv() {
                gone.push(address);
            }
        }
        self.page_went(gone, cx);
        let mut said = Vec::new();
        if let Some(Hosted { state: HostedState::Shown { page, .. }, .. }) = &mut self.hosted {
            let before = (page.loaded, page.problem.is_some());
            page.tick(cx);
            if before != (page.loaded, page.problem.is_some()) {
                cx.notify();
            }
            for (answer, _) in &left {
                if let Some(answer) = answer {
                    page.reply(answer, cx);
                }
            }
            while let Ok(one) = page.said.try_recv() {
                said.push(one);
            }
        }
        for (answer, open) in left {
            if answer.is_some() {
                self.last_reply = answer;
            }
            self.open(open, cx);
        }
        self.sync_assistant(cx);
        for one in said {
            self.page_said(&one, cx);
        }
    }

    /// A page went to addresses elsewhere: a click, or the page by itself (a refresh, a script). Nothing opens
    /// without the user's yes, with the whole address shown; one question at a time, the others are dropped.
    ///
    /// The question is the system's own alert, not one drawn in the window: the page's engine view lives in a
    /// surface of its own and can hold the keyboard, and the alert answers Return and Escape whatever holds it.
    pub fn page_went(&mut self, gone: Vec<String>, cx: &mut Context<Self>) {
        let Some(address) = gone.into_iter().find(|address| worktrail_view::places::openable_link(address)) else { return };
        // Once a page's address was refused, the page asks nothing more until another page is shown: a page that
        // goes elsewhere on a timer would otherwise put the alert up again after every Cancel.
        let page = self.page_identity();
        if self.address_asked || self.question().is_some() || self.form.is_some() || (page.is_some() && self.addresses_refused == page) {
            return;
        }
        let Some(handle) = crate::owned::main(&self.model.id, cx) else { return };
        let detail = format!("The page asks to go to\n{address}\n\nIt opens in the program of your Mac for it (a browser, Mail). Pages come from files and emails: open only an address you expected.");
        let Ok(answer) = handle.update(cx, |_, window, cx| window.prompt(PromptLevel::Warning, "Open this address?", Some(&detail), &["Open", "Cancel"], cx)) else { return };
        self.address_asked = true;
        cx.spawn(async move |this, cx| {
            let yes = answer.await == Ok(0);
            let _ = this.update(cx, |this, cx| {
                this.address_asked = false;
                if !yes {
                    this.addresses_refused = this.page_identity();
                }
                if yes {
                    let what = this.model.open_link(Some(&address));
                    this.open(what, cx);
                }
            });
        })
        .detach();
    }

    /// The page on screen: the viewer's file, or the tab's page; what a refusal of its addresses is kept for.
    fn page_identity(&self) -> Option<String> {
        let html = match &self.shown {
            Some(Shown::Html { path, .. }) => Some(path.clone()),
            _ => None,
        };
        self.viewer_page.as_ref().map(|(file, _, _)| file.clone()).or(html).or_else(|| self.hosted.as_ref().map(|hosted| hosted.key.clone()))
    }

    /// What the page on screen said (JSON), checked against what it was written with, then done.
    pub fn page_said(&mut self, said: &str, cx: &mut Context<Self>) {
        // Anything that is not an object of JSON is nothing.
        let Ok(serde_json::Value::Object(message)) = serde_json::from_str::<serde_json::Value>(said) else { return };
        let asked = match &self.page_written {
            Some(Written::Story(page)) => vec![Asked::Story(pages::story_request(&message, page))],
            Some(Written::Workstreams(page)) => vec![Asked::Workstreams(pages::workstream_request(&message, page))],
            None => Vec::new(),
        };
        for one in asked {
            let left = self.left.clone();
            match one {
                Asked::Story(request) => self.run(move |model| {
                    let answer = model.answer_story(request);
                    left.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).push(answer);
                }),
                // Of the workstreams' requests this window answers the two that only open something.
                Asked::Workstreams(WorkstreamRequest::OpenFile(file)) => self.run(move |model| {
                    let open = model.open_file(Some(&file));
                    left.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).push((None, open));
                }),
                Asked::Workstreams(request) => self.answer_workstreams(request, cx),
            }
        }
    }

    /// The page of the tab on screen, asked for once for a node and a tab.
    fn host(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let story = self.view.tab == DetailTab::Story;
        let key = match (&self.view.detail, self.view.tab) {
            (Some(detail), DetailTab::Story | DetailTab::Workstreams) => format!("{}|{}", detail.id, self.view.tab.id()),
            _ => return,
        };
        if self.hosted.as_ref().is_some_and(|hosted| hosted.key == key) {
            return;
        }
        // The engine's view can outlive what held it: it is taken off the screen before it is let go.
        if let Some(Hosted { state: HostedState::Shown { page, .. }, .. }) = &self.hosted {
            page.web.update(cx, |web, _| web.hide());
        }
        self.hosted = Some(Hosted { key: key.clone(), state: HostedState::Asking });
        self.page_written = None;
        // Asked from the narrative: the page of workstreams opens on that version.
        if !story && let Some(version) = self.view.version_to_show.clone() {
            self.page_focus = Some(version);
            self.run(|model| model.shown_asked());
        }
        let model = self.model.clone();
        let hidden = self.model.show_hidden();
        // The command that writes the page reads the node's emails and documents: away from the window's thread.
        let wrote = cx.background_spawn(async move { if story { model.story_page().map(Written::Story) } else { model.workstream_page().map(Written::Workstreams) } });
        cx.spawn_in(window, async move |this, cx| {
            let written = wrote.await;
            let _ = this.update_in(cx, |this, window, cx| {
                if this.hosted.as_ref().is_none_or(|hosted| hosted.key != key) {
                    return;
                }
                this.page_written = written.clone();
                let state = match written {
                    None => HostedState::Problem("The page could not be written; the message is above.".to_string()),
                    Some(written) => {
                        let (file, query) = match &written {
                            Written::Story(page) => (page.file.clone(), crate::pagebar::story_query(cx)),
                            Written::Workstreams(page) => (page.file.clone(), crate::pagebar::workstreams_query(page, this.page_focus.take(), hidden, cx)),
                        };
                        this.page_query = Some(query.clone());
                        match Page::open(&file, &query, window, cx) {
                            Ok(page) => HostedState::Shown { page },
                            Err(message) => HostedState::Problem(message),
                        }
                    }
                };
                this.hosted = Some(Hosted { key, state });
                cx.notify();
            });
        })
        .detach();
    }

    /// The engine draws its page itself, over the window: a page that is not to be seen is taken off the screen
    /// here, because leaving it out of what is drawn does not remove it. Away from its tab the page is let go; under
    /// a question or an email it is hidden and keeps its place.
    fn place_page(&mut self, asking: bool, cx: &mut Context<Self>) {
        let html = match &self.shown {
            Some(Shown::Html { path, .. }) => Some(path.clone()),
            _ => None,
        };
        if self.viewer_page.as_ref().is_some_and(|(file, _, _)| Some(file) != html.as_ref()) {
            self.drop_viewer_page(cx);
        }
        let seen = !asking && !self.html_source;
        if let Some((_, _, page)) = &self.viewer_page {
            page.web.update(cx, |web, _| if seen { web.show() } else { web.hide() });
        }
        let on_tab = self.view.detail.is_some() && matches!(self.view.tab, DetailTab::Story | DetailTab::Workstreams) && self.view.needs_root.is_none() && self.view.config_error.is_none() && !self.view.needs_init;
        let seen = on_tab && !asking && self.shown.is_none();
        if let Some(Hosted { state: HostedState::Shown { page, .. }, .. }) = &self.hosted {
            page.web.update(cx, |web, _| if seen { web.show() } else { web.hide() });
        }
        if !on_tab {
            self.hosted = None;
        }
    }

    fn hosted_page(&self, covered: bool, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme();
        let says = |text: String| div().id("page-says").test_support().aria_label(text.clone()).p_4().text_color(theme.muted_foreground).child(text).into_any_element();
        match self.hosted.as_ref().map(|hosted| &hosted.state) {
            None | Some(HostedState::Asking) => h_flex().id("page-says").test_support().aria_label("Writing the page…").p_4().gap_2().text_color(theme.muted_foreground).child(Spinner::new().small()).child("Writing the page…").into_any_element(),
            Some(HostedState::Problem(message)) => says(message.clone()),
            Some(HostedState::Shown { page, .. }) => match &page.problem {
                Some(message) => says(message.clone()),
                // The engine draws over everything of the window: while a question is asked the page steps aside.
                None if covered => says("The page comes back when the question is answered.".to_string()),
                None => div().size_full().child(page.web.clone()).into_any_element(),
            },
        }
    }

    /// Whether the keys are the Explorer's own. A field inside it (the search) has the same keys for itself: an
    /// arrow or a Return typed there is passed on and never moves or renames a node.
    fn in_list(&self, window: &Window, cx: &mut Context<Self>) -> bool {
        let own = self.explorer_focus.is_focused(window);
        if !own {
            cx.propagate();
        }
        own
    }

    /// Whether a key of the lists is theirs: the node's side has the keys, a list with rows that can be chosen is
    /// shown, and nothing is asked. Otherwise the key is passed on.
    fn in_lists(&self, window: &Window, cx: &mut Context<Self>) -> bool {
        let own = self.detail_focus.is_focused(window) && self.question().is_none() && self.form.is_none() && matches!(self.view.tab, DetailTab::Files | DetailTab::Documents | DetailTab::Emails | DetailTab::Attachments | DetailTab::Meetings);
        if !own {
            cx.propagate();
        }
        own
    }

    /// An operation asked for by its hot key or its menu item. One that needs a node does nothing without one; one
    /// this build does not have yet does nothing.
    fn operate(&mut self, asked: &crate::keys::Operate, window: &mut Window, cx: &mut Context<Self>) {
        use worktrail_view::shortcuts::ShortcutAction as Op;
        let Some(action) = asked.action() else { return };
        // While something is asked, only its own keys act.
        if self.question().is_some() || self.form.is_some() {
            return;
        }
        // What the menu shows disabled, its key does not do either.
        if !self.menu_state(cx).enabled(action) {
            return;
        }
        let tab = |tab: DetailTab| move |model: &Arc<Workspace>| model.set_tab(tab);
        let node = |what: &'static str, this: &mut Self, cx: &mut Context<Self>| {
            if let Some(id) = this.view.selection.clone() {
                this.node_do(&NodeDo { id: id.into(), what: what.into() }, cx);
            }
        };
        match action {
            Op::NewWindow => open_main(self.desk.clone(), self.desk.next_window(), self.home.clone(), cx),
            Op::OpenInNewWindow => node("window", self, cx),
            Op::Search => {
                // The search field is the Project Explorer's: it comes back for it.
                if self.explorer_hidden {
                    self.explorer_hidden = false;
                    let _ = worktrail_view::memory::ViewMemory::new(cx.global::<crate::keys::Keys>().store.clone()).save_flag(false, EXPLORER_HIDDEN_KEY);
                    cx.notify();
                }
                self.search.update(cx, |field, cx| field.focus(window, cx))
            }
            Op::ShowHidden => {
                let shown = self.model.show_hidden();
                self.run(move |model| model.set_show_hidden(!shown));
            }
            Op::Refresh => self.run(|model| model.refresh()),
            Op::NewNode => {
                let parent = self.model.selected_item();
                self.run(move |model| model.set_sheet(Some(ActiveSheet::NewNode { parent })));
            }
            Op::NewTopNode => self.run(|model| model.set_sheet(Some(ActiveSheet::NewNode { parent: None }))),
            // With no node chosen it is the whole tree that is compared (the Swift app's "or the tree").
            Op::UpdateFromFolders if self.view.selection.is_none() => self.run(|model| model.update_from_disk(None)),
            Op::UpdateFromFolders => node("update", self, cx),
            Op::PreviousNode => self.run(|model| model.select_node(-1)),
            Op::NextNode => self.run(|model| model.select_node(1)),
            Op::Rename => node("rename", self, cx),
            Op::MoveNode => node("move", self, cx),
            Op::MoveUp => node("up", self, cx),
            Op::MoveDown => node("down", self, cx),
            Op::ToHistory => node("history", self, cx),
            Op::HideNode => node("hide", self, cx),
            Op::MoveToTrash if self.detail_focus.is_focused(window) && !self.lists.chosen.is_empty() && matches!(self.view.tab, DetailTab::Files | DetailTab::Documents | DetailTab::Emails | DetailTab::Attachments) => self.list_key("trash", cx),
            Op::MoveToTrash => node("trash", self, cx),
            Op::OpenInCmux => node("cmux", self, cx),
            Op::ShowInFinder => node("finder", self, cx),
            Op::ProjectSettings => node("settings", self, cx),
            Op::ToggleSidebar => self.toggle_explorer(cx),
            Op::OpenTree => self.choose_root(cx),
            Op::AddExistingFolders => self.run(|model| model.set_sheet(Some(ActiveSheet::Adopt))),
            Op::AddFoldersInside => {
                if let Some(item) = self.model.selected_item() {
                    self.run(move |model| model.add_folders_inside(&item));
                }
            }
            Op::AddTopFolders => self.choose_top_folders(cx),
            Op::AddNote => self.add_note(window, cx),
            Op::OpenClaude => {
                if let Some(item) = self.model.selected_item() {
                    self.run(move |model| {
                        model.open_claude(&item);
                    });
                }
            }
            Op::LinkMeeting if self.view.selection.is_some() => self.run(|model| model.set_sheet(Some(ActiveSheet::LinkMeeting))),
            Op::IncludeSubnodes => {
                let deep = !self.view.include_subnodes;
                self.run(move |model| model.set_include_subnodes(deep));
            }
            Op::AddEmails => self.add_emails(cx),
            Op::ToggleAssistant => self.run(|model| model.toggle_assistant()),
            Op::AssistantWindow => {
                let to = if self.view.assistant_placement == AssistantPlacement::Window { AssistantPlacement::Panel } else { AssistantPlacement::Window };
                self.run(move |model| model.set_assistant_placement(to));
            }
            Op::NewConversation => {
                let talks = self.desk.assistant().clone();
                let seen = talks.snapshot();
                if matches!(seen.status, worktrail_view::assistant::talks::Status::Ready) && !seen.talk.running {
                    talks.new_conversation();
                }
            }
            Op::StopAnswer => self.desk.assistant().stop_answer(),
            Op::AssistantTasks => self.pane_do(|pane, cx| pane.toggle_tasks(cx), cx),
            Op::AssistantHistory => self.pane_do(|pane, cx| pane.toggle_history(cx), cx),
            Op::AssistantActivity => self.pane_do(|pane, cx| {
                let to = !pane.shows_activity();
                pane.show_activity(to, cx);
            }, cx),
            Op::AddReference if self.view.selection.is_some() => self.run(|model| model.set_sheet(Some(ActiveSheet::AddReference))),
            Op::Notes => self.run(tab(DetailTab::Notes)),
            Op::Files => self.run(tab(DetailTab::Files)),
            Op::Documents => self.run(tab(DetailTab::Documents)),
            Op::Meetings => self.run(tab(DetailTab::Meetings)),
            Op::Emails => self.run(tab(DetailTab::Emails)),
            Op::Attachments => self.run(tab(DetailTab::Attachments)),
            Op::References => self.run(tab(DetailTab::References)),
            Op::Workstreams => self.run(tab(DetailTab::Workstreams)),
            Op::Story => self.run(tab(DetailTab::Story)),
            _ => {}
        }
    }

    /// What a node's menu asked. The node is looked up again: the menu was made a moment ago.
    fn node_do(&mut self, action: &NodeDo, cx: &mut Context<Self>) {
        let Some(item) = all_nodes(&self.view.roots).into_iter().find(|node| node.id == action.id.as_ref()) else { return };
        match action.what.as_ref() {
            "new" => self.run(move |model| model.set_sheet(Some(ActiveSheet::NewNode { parent: Some(item) }))),
            "rename" => self.run(move |model| model.set_sheet(Some(ActiveSheet::Rename(item)))),
            "settings" => self.run(move |model| model.set_sheet(Some(ActiveSheet::ProjectSettings(item)))),
            "move" => self.run(move |model| model.set_sheet(Some(ActiveSheet::Move(item)))),
            "up" => self.run(move |model| {
                model.move_by(&item, -1);
            }),
            "down" => self.run(move |model| {
                model.move_by(&item, 1);
            }),
            "window" => open_main(self.desk.clone(), self.desk.window_on(&item.id), self.home.clone(), cx),
            "finder" => {
                let what = self.model.show_in_finder(Some(&self.model.folder(&item)));
                self.open(what, cx);
            }
            "update" => self.run(move |model| model.update_from_disk(Some(&item))),
            "history" => self.run(move |model| {
                model.archive(&item, !item.is_archived());
            }),
            "hide" => self.run(move |model| {
                model.hide(&item, !item.is_hidden());
            }),
            "trash" => self.run(move |model| model.ask_removal(Some(item))),
            "cmux" => self.later(move |model| {
                let what = model.open_in_cmux(Some(&model.folder(&item)));
                Box::new(move |this, cx| this.open(what, cx))
            }),
            "claude" => self.run(move |model| {
                model.open_claude(&item);
            }),
            "inside" => self.run(move |model| model.add_folders_inside(&item)),
            "untop" => self.run(move |model| {
                model.remove_top_folder(&item);
            }),
            // The mail menu's: they are the selected node's, and it is the one the menu was made for.
            _ if self.view.selection.as_deref() != Some(item.id.as_str()) => {}
            "mailbox" => {
                self.local = Some(Local::MailboxFolder { node: item.id.clone(), current: self.view.detail.as_ref().and_then(|detail| detail.mailbox_folder.clone()) });
                cx.notify();
            }
            "mailbox-show" => self.run(|model| {
                model.open_mailbox_folder();
            }),
            "gather" => self.ask_gather(),
            "collect" => self.ask_collect(),
            "mail-checked" => self.run(|model| {
                model.mark_mail_checked();
            }),
            _ => {}
        }
    }

    /// What a row's menu asked: the row is found again in the list it names.
    pub(crate) fn row_do(&mut self, action: &RowDo, cx: &mut Context<Self>) {
        let (list, key, what) = (action.row.as_ref(), action.key.as_ref(), action.what.as_ref());
        match list {
            "bar" => return self.bar(&action.what, cx),
            "file" if self.files_do(key, what, cx) => return,
            "document" | "folder" if self.documents_do(list, key, what, cx) => return,
            "attachments-history" => {
                match what {
                    "toggle" => self.bar(&"attachments-history".into(), cx),
                    "back-all" => {
                        let files: Vec<String> = self.view.attachments.iter().filter(|attachment| attachment.is_archived()).map(|attachment| attachment.file.clone()).collect();
                        self.run(move |model| {
                            model.archive_attachments(&files, false);
                        });
                    }
                    _ => {}
                }
                return;
            }
            "mailfolder" | "conversation" | "email" | "attachment" | "meeting" if self.mail_do(list, key, what, cx) => return,
            _ => {}
        }
        match list {
            "meeting" => {
                let Some(meeting) = self.view.meetings.iter().find(|meeting| format!("{}|{}", meeting.node, meeting.folder) == key).cloned() else { return };
                match what {
                    "open" => {
                        let what = self.model.open_file(meeting.transcript.as_deref());
                        self.open(what, cx);
                    }
                    "finder" => {
                        let what = self.model.show_in_finder(meeting.path.as_deref());
                        self.open(what, cx);
                    }
                    "unlink" => self.run(move |model| {
                        model.unlink(&meeting);
                    }),
                    _ => {}
                }
                return;
            }
            "folder" => {
                let Some(folder) = self.view.document_folders.iter().find(|folder| folder.path == key).cloned() else { return };
                match what {
                    "new" => self.local = Some(Local::NewDocumentFolder { node: folder.node.clone(), inside: folder.path.clone() }),
                    "rename" => self.local = Some(Local::RenameDocumentFolder(folder)),
                    "remove" => self.asking = Some(Question::Folder(folder)),
                    _ => {}
                }
                cx.notify();
                return;
            }
            "reference-to" | "reference-from" => {
                let id = key.to_string();
                match what {
                    "go" => self.run(move |model| model.reveal(&id)),
                    "remove" if list == "reference-to" => self.run(move |model| {
                        model.remove_reference(&id);
                    }),
                    _ => {}
                }
                return;
            }
            _ => {}
        }
        let found = match list {
            "file" => self.view.files.iter().position(|file| file.file == key),
            "document" => self.view.documents.iter().position(|document| document.file == key),
            "email" => self.view.emails.iter().position(|email| email.id() == key),
            "attachment" => self.view.attachments.iter().position(|attachment| attachment.file == key),
            _ => None,
        };
        let Some(index) = found else { return };
        let (path, title, node, note): (String, String, String, Option<String>) = match list {
            "file" => match self.view.files.get(index) {
                Some(file) => (file.file.clone(), file.name.clone(), file.node.clone(), file.note.clone()),
                None => return,
            },
            "document" => match self.view.documents.get(index) {
                Some(document) => (document.file.clone(), document.name.clone(), document.node.clone(), document.note.clone()),
                None => return,
            },
            "email" => match self.view.emails.get(index) {
                Some(email) => (email.folder.clone(), email.subject.clone(), email.node.clone(), email.note.clone()),
                None => return,
            },
            "attachment" => match self.view.attachments.get(index) {
                Some(attachment) => (attachment.file.clone(), attachment.name.clone(), attachment.node.clone(), attachment.note.clone()),
                None => return,
            },
            _ => return,
        };
        match (list, what) {
            (_, "open") => {
                let what = self.model.open_file(Some(&path));
                self.open(what, cx);
            }
            (_, "finder") => {
                let what = self.model.show_in_finder(Some(&path));
                self.open(what, cx);
            }
            (_, "note") => self.run(move |model| model.edit_note(&title, &node, Some(&path), note.as_deref())),
            ("file", "rename") => {
                self.local = Some(Local::RenameFile(self.view.files[index].clone()));
                cx.notify();
            }
            ("file", "mkdir") => {
                self.local = Some(Local::NewFolder { inside: self.view.files[index].path.clone() });
                cx.notify();
            }
            ("document", "rename") => {
                self.local = Some(Local::RenameDocument(self.view.documents[index].clone()));
                cx.notify();
            }
            ("document", "unmark") => {
                let document = self.view.documents[index].clone();
                self.run(move |model| {
                    model.unmark_document(&document);
                });
            }
            ("email", "trash") => {
                let email = self.view.emails[index].clone();
                self.run(move |model| model.ask_trash(TrashRequest::Email(Box::new(email))));
            }
            ("attachment", "document") => {
                let attachment = self.view.attachments[index].clone();
                self.run(move |model| {
                    model.mark_attachments(std::slice::from_ref(&attachment.file), !attachment.is_document());
                });
            }
            ("attachment", "history") => {
                let attachment = self.view.attachments[index].clone();
                self.run(move |model| {
                    model.archive_attachments(std::slice::from_ref(&attachment.file), !attachment.is_archived());
                });
            }
            ("attachment", "trash") => {
                let attachment = &self.view.attachments[index];
                let file = TrashFile { node: attachment.node.clone(), name: attachment.name.clone(), file: attachment.file.clone() };
                self.run(move |model| model.ask_trash(TrashRequest::Attachments(vec![file])));
            }
            _ => {}
        }
    }

    /// The header's fields are filled again when another node is shown or its status changed.
    fn sync_header(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let now = self.view.detail.as_ref().map(|detail| (detail.id.clone(), detail.status.clone()));
        if now == self.header_of {
            return;
        }
        let status = now.as_ref().and_then(|(_, status)| status.clone()).unwrap_or_default();
        self.status.update(cx, |field, cx| field.set_value(status, window, cx));
        self.tag.update(cx, |field, cx| field.set_value("", window, cx));
        self.header_of = now;
    }

    fn question(&self) -> Option<Question> {
        if let Some(item) = &self.view.pending_removal {
            return Some(Question::Remove(item.clone()));
        }
        if let Some(root) = &self.view.pending_root {
            return Some(Question::SyncedRoot(root.clone()));
        }
        if let Some(top) = &self.view.pending_top {
            return Some(Question::SyncedTop(top.clone()));
        }
        self.view.pending_trash.clone().map(Question::Trash).or_else(|| self.asking.clone())
    }

    fn answer(&mut self, yes: bool) {
        let Some(question) = self.question() else { return };
        if matches!(question, Question::Files(_) | Question::Folder(_) | Question::Recording(_)) {
            self.asking = None;
            self.dirty.store(true, Ordering::SeqCst);
            if yes {
                self.run(move |model| match question {
                    Question::Files(files) => {
                        model.remove_files(&files);
                    }
                    Question::Folder(folder) => {
                        model.remove_document_folder(&folder);
                    }
                    Question::Recording(meeting) => {
                        model.move_recording(&meeting, false);
                    }
                    _ => {}
                });
            }
            return;
        }
        self.run(move |model| match question {
            Question::Files(_) | Question::Folder(_) | Question::Recording(_) => {}
            Question::Remove(item) if yes => {
                model.remove(&item);
            }
            Question::Remove(_) => model.ask_removal(None),
            Question::SyncedRoot(root) if yes => model.use_root(&root.path),
            Question::SyncedTop(top) if yes => model.add_top_folders(&top.paths),
            Question::Trash(request) if yes => {
                model.trash(&request);
            }
            Question::SyncedRoot(_) | Question::SyncedTop(_) | Question::Trash(_) => model.cancel_pending(),
        });
    }

    /// Adds what is written in the note field to the node's notes; nothing when it is empty or no node is chosen.
    fn add_note(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let text = self.note.read(cx).value().to_string();
        if text.trim().is_empty() || self.view.selection.is_none() || self.view.tab != DetailTab::Notes {
            return;
        }
        self.note.update(cx, |note, cx| note.set_value("", window, cx));
        self.run(move |model| {
            model.add_note(&text);
        });
    }

    /// Folders from anywhere on the disk, to become project collections: synced ones are asked about first.
    pub(crate) fn choose_top_folders(&mut self, cx: &mut Context<Self>) {
        let paths = cx.prompt_for_paths(PathPromptOptions { files: false, directories: true, multiple: true, prompt: Some("Add as Project Collections".into()) });
        let (model, worker, home) = (self.model.clone(), self.worker.clone(), self.home.clone());
        cx.spawn(async move |_, _| {
            if let Ok(Ok(Some(paths))) = paths.await {
                let paths: Vec<String> = paths.iter().map(|path| path.to_string_lossy().into_owned()).collect();
                worker.run(move || model.offer_top_folders(&paths, &home));
            }
        })
        .detach();
    }

    fn choose_root(&mut self, cx: &mut Context<Self>) {
        let paths = cx.prompt_for_paths(PathPromptOptions { files: false, directories: true, multiple: false, prompt: Some("Use This Folder".into()) });
        let model = self.model.clone();
        let worker = self.worker.clone();
        let home = self.home.clone();
        cx.spawn(async move |_, _| {
            if let Ok(Ok(Some(paths))) = paths.await
                && let Some(path) = paths.first().map(|path| path.to_string_lossy().into_owned())
            {
                worker.run(move || model.offer_root(&path, &home));
            }
        })
        .detach();
    }

    /// Shows a file of the node beside its list. Reading and drawing pages happen away from the window's thread.
    pub(crate) fn show_file(&mut self, title: String, file: String, cx: &mut Context<Self>) {
        self.page_in_view = 0;
        self.shown_email = None;
        self.shown = Some(Shown::Loading(title.clone()));
        self.shown_file = Some(file.clone());
        cx.notify();
        let model = self.model.clone();
        let folder = self.view.detail.as_ref().map(|detail| detail.folder.clone());
        let asked = file.clone();
        let quick_look = cx.global::<crate::keys::Keys>().store().flag(QUICK_LOOK_KEY).unwrap_or(false);
        let load = cx.background_spawn(async move { read(&model, folder, &title, &file, quick_look) });
        cx.spawn(async move |this, cx| {
            let shown = load.await;
            let _ = this.update(cx, |this, cx| {
                // Another item was chosen meanwhile: this answer is late.
                if this.shown_file.as_deref() == Some(asked.as_str()) && matches!(this.shown, Some(Shown::Loading(_))) {
                    this.shown = Some(shown);
                    cx.notify();
                }
            });
        })
        .detach();
    }

    pub(crate) fn open(&self, what: Option<Open>, cx: &mut App) {
        // A test's window opens nothing outside: what would be opened is written down instead.
        if let Some(dry) = cx.try_global::<DryOpen>() {
            if let Some(what) = what {
                dry.0.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).push(what);
            }
            return;
        }
        match what {
            Some(Open::File(path)) => cx.open_with_system(Path::new(&path)),
            Some(Open::Finder(path)) => cx.reveal_path(Path::new(&path)),
            // Only what `Workspace::open_link` gave: an address of the web or of mail.
            Some(Open::Link(link)) => cx.open_url(&link),
            // The program the user's settings name, left running by itself; what it prints is nobody's.
            Some(Open::Program { command, arguments }) => {
                use std::process::Stdio;
                if let Err(error) = std::process::Command::new(&command).args(&arguments).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn() {
                    self.model.say(&format!("{command} could not be started: {error}"));
                }
            }
            None => {}
        }
    }
}

/// Set by a test: what the window would open outside (a file, the Finder, an address, a program) is written down
/// here instead of being opened.
#[derive(Default)]
pub struct DryOpen(pub Arc<Mutex<Vec<Open>>>);

impl Global for DryOpen {}

/// A file made ready to show, away from the window's thread. What it is comes from the file's own name, never from
/// the title it is shown under (an email's subject is not a file name).
fn read(model: &Workspace, folder: Option<String>, title: &str, file: &str, quick_look: bool) -> Shown {
    let title = title.to_string();
    let name = Path::new(file).file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default();
    let kind = extension(&name);
    if PICTURES.contains(&kind.as_str()) {
        return Shown::Picture { title, ratio: ratio_of(Path::new(file)), path: PathBuf::from(file) };
    }
    let paged = PAGED.contains(&kind.as_str());
    if paged && quick_look {
        return Shown::Other { title, path: file.to_string() };
    }
    if kind == "pdf" || paged {
        let Some(inside) = folder.as_ref().and_then(|folder| Path::new(file).strip_prefix(folder).ok()) else { return Shown::Other { title, path: file.to_string() } };
        // A Word or PowerPoint file is drawn through LibreOffice's PDF of it (`file pictures` asks `file render`).
        return match model.page_pictures(&inside.to_string_lossy()) {
            Ok(pages) => Shown::Pages { title, pages: pages.into_iter().map(|page| (PathBuf::from(&page), ratio_of(Path::new(&page)))).collect() },
            Err(error) if paged => Shown::Unpaged { title, path: file.to_string(), message: error.message },
            Err(error) => Shown::Problem { title, message: error.message },
        };
    }
    if kind == "html" || kind == "htm" {
        return match std::fs::read(file) {
            Ok(bytes) => Shown::Html { title, path: file.to_string(), source: Arc::new(TextContent::from_bytes(&name, &bytes)) },
            Err(error) => Shown::Problem { title, message: error.to_string() },
        };
    }
    match std::fs::read(file) {
        // A Markdown file is not parsed here: the window draws it a piece at a time (`markdown_pieces`) with the kit's
        // view. Parsing all of it into blocks took seconds and more than a gigabyte for a file of a few megabytes.
        Ok(bytes) if (kind == "md" || kind == "markdown") && std::str::from_utf8(&bytes).is_ok() => {
            let text = std::str::from_utf8(bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(&bytes)).unwrap_or_default().to_string();
            Shown::Text { content: Arc::new(TextContent { shown: text.clone(), text, blocks: Some(Vec::new()) }), plain: false, title }
        }
        Ok(bytes) if std::str::from_utf8(&bytes).is_ok() => Shown::Text { content: Arc::new(TextContent::from_bytes(&name, &bytes)), plain: kind == "txt" || kind.is_empty(), title },
        Ok(_) => Shown::Other { title, path: file.to_string() },
        Err(error) => Shown::Problem { title, message: error.to_string() },
    }
}

/// A picture's width over its height, from the head of a PNG file; a page of A4 upright for anything else. An
/// element that shows a picture needs it: a picture has no size of its own until it is loaded.
pub fn ratio_of(file: &Path) -> f32 {
    use std::io::Read as _;
    let mut head = [0u8; 24];
    let read = std::fs::File::open(file).and_then(|mut file| file.read_exact(&mut head));
    let number = |at: usize| u32::from_be_bytes([head[at], head[at + 1], head[at + 2], head[at + 3]]) as f32;
    if read.is_ok() && head.starts_with(b"\x89PNG") && number(16) > 0. && number(20) > 0. {
        return number(16) / number(20);
    }
    210. / 297.
}

fn zone() -> jiff::tz::TimeZone {
    jiff::tz::TimeZone::system()
}

pub(crate) fn when(text: Option<&str>) -> String {
    format::brief(text, &zone(), FormatLocale::EnGb)
}


impl Shell {
    fn explorer(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let selection = self.view.selection.clone();
        let rows = self.rows.iter().enumerate().map(|(ix, row)| {
            let indent = px(8. + 14. * row.depth as f32);
            match &row.item {
                None => {
                    let under = row.history_of.clone().unwrap_or_default();
                    let open = self.view.history_open.contains(&under);
                    h_flex()
                        .id(SharedString::from(format!("history-{under}")))
                        .h(px(24.))
                        .pl(indent)
                        .gap_1()
                        .text_color(theme.muted_foreground)
                        .child(crate::icons::icon(if open { IconName::ChevronDown } else { IconName::ChevronRight }).xsmall())
                        .child(format!("History ({})", row.count))
                        .on_click(cx.listener(move |this, _, _, _| {
                            let under = under.clone();
                            this.run(move |model| model.set_history_open(&under, !open));
                        }))
                        .into_any_element()
                }
                Some(item) => {
                    let selected = selection.as_deref() == Some(item.id.as_str());
                    let closed = self.view.collapsed.contains(&item.id);
                    let parent = !item.children.is_empty();
                    let (id, toggled) = (item.id.clone(), item.id.clone());
                    // The counts as Swift shows them: an icon and a number for emails, documents and meetings.
                    let counts: Vec<(IconName, i64)> = [(IconName::Mail, item.emails), (IconName::FileText, item.documents), (IconName::Calendar, item.meetings)].into_iter().filter(|(_, n)| *n > 0).collect();
                    let said_counts = counts.iter().map(|(_, n)| n.to_string()).collect::<Vec<_>>().join(" ");
                    h_flex()
                        .id(SharedString::from(format!("node-{}", item.id)))
                        .test_support()
                        .aria_label(item.title.clone())
                        .h(px(26.))
                        .pl(indent)
                        .pr_2()
                        .gap_1()
                        .when(selected, |row| row.bg(theme.accent).text_color(theme.accent_foreground))
                        .when(item.is_hidden() || item.is_archived(), |row| row.opacity(0.55))
                        .child(
                            div()
                                .id(("twist", ix))
                                .w(px(14.))
                                .flex_none()
                                .children(parent.then(|| crate::icons::icon(if closed { IconName::ChevronRight } else { IconName::ChevronDown }).xsmall()))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    cx.stop_propagation();
                                    let id = toggled.clone();
                                    this.run(move |model| model.set_collapsed(&id, !closed));
                                })),
                        )
                        .child(crate::icons::icon(match item.kind {
                            NodeKind::Folder => IconName::Folder,
                            NodeKind::Project => IconName::Briefcase,
                            NodeKind::Topic => IconName::Tag,
                        }).text_color(theme.muted_foreground))
                        .child(div().flex_1().min_w_0().truncate().when(item.kind == NodeKind::Folder, |d| d.font_weight(FontWeight::SEMIBOLD)).child(item.title.clone()))
                        .children(self.desk.assistant().task_in_node(&item.id).map(|talk| {
                            let health = self.desk.assistant().health(&talk);
                            let said = match health {
                                worktrail_view::assistant::TaskHealth::Working => "The assistant is working here".to_string(),
                                worktrail_view::assistant::TaskHealth::Waiting => "The assistant waits for your approval here".to_string(),
                                worktrail_view::assistant::TaskHealth::Quiet { seconds } => format!("Nothing came from the assistant here for {}", worktrail_view::assistant::TaskHealth::span(seconds)),
                            };
                            let mark = match health {
                                worktrail_view::assistant::TaskHealth::Working => Spinner::new().xsmall().into_any_element(),
                                worktrail_view::assistant::TaskHealth::Waiting => crate::icons::icon(IconName::Hand).xsmall().text_color(theme.warning).into_any_element(),
                                worktrail_view::assistant::TaskHealth::Quiet { .. } => crate::icons::icon(IconName::TriangleAlert).xsmall().text_color(theme.warning).into_any_element(),
                            };
                            div().id(SharedString::from(format!("task-mark-{}", item.id))).test_support().aria_label(said).flex_none().child(mark)
                        }))
                        .child(h_flex().id(SharedString::from(format!("counts-{}", item.id))).test_support().aria_label(said_counts).flex_none().gap_1().text_xs().text_color(theme.muted_foreground).children(counts.into_iter().map(|(name, n)| h_flex().gap(px(2.)).child(crate::icons::icon(name).xsmall()).child(n.to_string()))))
                        .on_click(cx.listener(move |this, _, window, cx| {
                            window.focus(&this.explorer_focus, cx);
                            let id = id.clone();
                            this.run(move |model| model.select(Some(&id)));
                        }))
                        // Dragged onto a node beside it, the node takes its place: the tool refuses any other move.
                        .on_drag(DraggedNode { ix, title: item.title.clone() }, |dragged, _, _, cx| cx.new(|_| dragged.clone()))
                        .drag_over::<DraggedNode>(|row, _, _, cx| row.border_t_2().border_color(cx.theme().primary))
                        .on_drop(cx.listener(move |this, dragged: &DraggedNode, _, _| {
                            let from = dragged.ix;
                            if from != ix {
                                // Onto a row below, it goes after it; onto one above, before it.
                                let to = if from < ix { ix + 1 } else { ix };
                                this.run(move |model| {
                                    model.move_row(from, to);
                                });
                            }
                        }))
                        .context_menu({
                            let (id, hidden, archived, outside) = (SharedString::from(item.id.clone()), item.is_hidden(), item.is_archived(), item.is_external());
                            let collection = !item.path.contains('/');
                            move |menu, _, _| {
                                let ask = |what: &'static str| -> Box<dyn Action> { Box::new(NodeDo { id: id.clone(), what: what.into() }) };
                                let menu = menu.menu("New Node Inside…", ask("new")).menu("Rename…", ask("rename"));
                                let menu = if outside { menu } else { menu.menu("Move…", ask("move")) };
                                let menu = menu
                                    .menu("Move Up", ask("up"))
                                    .menu("Move Down", ask("down"))
                                    .separator()
                                    .menu("Open in New Window", ask("window"))
                                    .menu("Show in Finder", ask("finder"))
                                    .menu(if collection { "Project Collection Settings…" } else { "Project Settings…" }, ask("settings"))
                                    .menu("Update From Its Folders", ask("update"))
                                    .menu("Add Folders From Inside…", ask("inside"))
                                    .separator()
                                    .menu("Open in cmux", ask("cmux"))
                                    .menu("Open Claude Code Here", ask("claude"))
                                    .separator()
                                    .menu(if archived { "Move Back From History" } else { "Move to History" }, ask("history"))
                                    .menu(if hidden { "Show Again" } else { "Hide" }, ask("hide"));
                                // A collection whose folder is outside the tree's is taken out another way.
                                if outside { menu.separator().menu("Remove From the Tree (the Folder Stays)", ask("untop")) } else { menu.separator().menu("Move to Trash…", ask("trash")) }
                            }
                        })
                        .into_any_element()
                }
            }
        });
        v_flex()
            .id("explorer")
            .test_support()
            .aria_label("Project Explorer")
            .key_context("Explorer")
            .track_focus(&self.explorer_focus)
            .on_action(cx.listener(|this, _: &RowUp, window, cx| if this.in_list(window, cx) { this.run(|model| model.select_node(-1)) }))
            .on_action(cx.listener(|this, _: &RowDown, window, cx| if this.in_list(window, cx) { this.run(|model| model.select_node(1)) }))
            .on_action(cx.listener(|this, _: &RowLeft, window, cx| if this.in_list(window, cx) {
                this.run(|model| {
                    model.arrow(true);
                })
            }))
            .on_action(cx.listener(|this, _: &RowRight, window, cx| if this.in_list(window, cx) {
                this.run(|model| {
                    model.arrow(false);
                })
            }))
            .on_action(cx.listener(|this, _: &RenameSelected, window, cx| {
                // Return in the Explorer renames; while something is asked, Return answers it.
                if !this.in_list(window, cx) {
                    return;
                }
                if this.question().is_some() {
                    this.answer(true);
                } else if this.form.is_some() {
                    this.submit_form(cx);
                } else if let Some(item) = this.model.selected_item() {
                    this.run(move |model| model.set_sheet(Some(ActiveSheet::Rename(item))));
                }
            }))
            // Folders dropped from the Finder are offered as project collections (synced ones are asked about first).
            .on_drop(cx.listener(|this, dropped: &ExternalPaths, _, _| {
                let paths: Vec<String> = dropped.paths().iter().filter(|path| path.is_dir()).map(|path| path.to_string_lossy().into_owned()).collect();
                if !paths.is_empty() {
                    let home = this.home.clone();
                    this.run(move |model| model.offer_top_folders(&paths, &home));
                }
            }))
            .w(px(self.explorer_width))
            .flex_none()
            .h_full()
            .border_r_1()
            .border_color(theme.border)
            .bg(theme.sidebar)
            .child(h_flex().h(px(34.)).px_2().justify_between().border_b_1().border_color(theme.border).child(div().font_weight(FontWeight::SEMIBOLD).child("Project Explorer")).child(
                Button::new("show-hidden").ghost().small().label(if self.model.show_hidden() { "Hide Hidden" } else { "Show Hidden" }).on_click(cx.listener(|this, _, _, _| {
                    let shown = this.model.show_hidden();
                    this.run(move |model| model.set_show_hidden(!shown));
                })),
            ))
            .child(
                h_flex()
                    .px_2()
                    .py_1()
                    .gap_1()
                    .border_b_1()
                    .border_color(theme.border)
                    .child(Button::new("new-node").ghost().small().label("New…").on_click(cx.listener(|this, _, _, _| {
                        let parent = this.model.selected_item();
                        this.run(move |model| model.set_sheet(Some(ActiveSheet::NewNode { parent })));
                    })))
                    .child(Button::new("explorer-add").ghost().small().label("＋").tooltip("Add to the tree").dropdown_menu({
                        let hidden = self.model.show_hidden();
                        move |menu, _, _| {
                            use worktrail_view::shortcuts::ShortcutAction as Op;
                            let ask = |action: Op| -> Box<dyn Action> { Box::new(crate::keys::Operate::of(action)) };
                            menu.label("New Node")
                                .menu("Inside the Selected Node…", ask(Op::NewNode))
                                .menu("As a Project Collection…", ask(Op::NewTopNode))
                                .separator()
                                .label("Folders")
                                .menu("Project Collections From Folders on Disk…", ask(Op::AddTopFolders))
                                .menu("From the Folders Inside the Selected Node…", ask(Op::AddFoldersInside))
                                .menu("From Existing Folders…", ask(Op::AddExistingFolders))
                                .separator()
                                .menu("Update the Selected Node From Its Folders", ask(Op::UpdateFromFolders))
                                .menu("Update the Whole Tree From Its Folders", Box::new(UpdateTree))
                                .separator()
                                .menu_with_check("Show Hidden", hidden, ask(Op::ShowHidden))
                        }
                    }))
                    .child(Button::new("refresh").icon(gpui_kit::assets::IconName::RefreshCw).loading(self.view.working > 0).ghost().small().label(if self.view.working > 0 { "Working…" } else { "Refresh" }).on_click(cx.listener(|this, _, _, _| this.run(|model| model.refresh())))),
            )
            .child(div().px_2().py_1().child(Input::new(&self.search).id("search").small()))
            .child(match &self.view.hits {
                None => div().id("explorer-rows").flex_1().min_h_0().overflow_y_scroll().children(rows).into_any_element(),
                Some(hits) => v_flex()
                    .id("hits")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .child({
                        let deep = self.view.search_transcripts;
                        h_flex().px_2().child(Button::new("search-transcripts").ghost().small().label(format!("{} Also in meeting transcripts", if deep { "☑" } else { "☐" })).on_click(cx.listener(move |this, _, _, _| {
                            let text = this.view.search_text.clone();
                            this.run(move |model| {
                                model.set_search(&text, !deep);
                                model.run_search();
                            });
                        })))
                    })
                    .child(h_flex().px_2().justify_between().text_xs().text_color(theme.muted_foreground).child(div().id("hits-said").test_support().aria_label(if hits.is_empty() { format!("Nothing found for “{}”", self.view.search_text) } else { format!("{} result(s) for “{}”", hits.len(), self.view.search_text) }).child(if hits.is_empty() { format!("Nothing found for “{}”", self.view.search_text) } else { format!("{} result(s) for “{}”", hits.len(), self.view.search_text) })).child(Button::new("clear-search").ghost().small().label("Clear").on_click(cx.listener(|this, _, window, cx| {
                        this.search.update(cx, |field, cx| field.set_value("", window, cx));
                        this.run(|model| {
                            model.set_search("", false);
                            model.run_search();
                        });
                    }))))
                    .children(hits.iter().enumerate().map(|(ix, hit)| {
                        let chosen = hit.clone();
                        v_flex()
                            .id(SharedString::from(format!("hit-{ix}")))
                            .test_support()
                            .aria_label(format!("{}: {}", hit.node, hit.text))
                            .px_2()
                            .py_1()
                            .border_b_1()
                            .border_color(theme.border)
                            .child(
                                h_flex()
                                    .items_start()
                                    .gap_2()
                                    .child(crate::icons::icon(match hit.r#type.as_str() {
                                        "note" => IconName::StickyNote,
                                        "document" => IconName::FileText,
                                        "email" => IconName::Mail,
                                        "attachment" => IconName::Paperclip,
                                        "meeting" => IconName::Mic,
                                        "transcript" => IconName::MessageSquareText,
                                        _ => IconName::Layers,
                                    }).text_color(theme.muted_foreground))
                                    .child(v_flex().flex_1().min_w_0().child(div().text_sm().line_clamp(3).child(hit.text.clone())).child(div().text_xs().text_color(theme.muted_foreground).truncate().child(format!("{} · {}", hit.r#type, hit.node)))),
                            )
                            .on_click(cx.listener(move |this, _, _, _| {
                                let hit = chosen.clone();
                                this.run(move |model| model.open_hit(&hit));
                            }))
                    }))
                    .into_any_element(),
            })
            .child(div().px_2().py_1().text_xs().text_color(theme.muted_foreground).truncate().child(self.view.root_path.clone()))
    }

    /// Under Meetings, Emails and Attachments: the files of the node's folder the user marked as such.
    fn marked_files(&self, role: FileRole, cx: &mut Context<Self>) -> Option<Div> {
        let files: Vec<CaseFile> = self.view.files.iter().filter(|file| !file.is_folder() && file.role == Some(role)).cloned().collect();
        if files.is_empty() {
            return None;
        }
        let theme = cx.theme().clone();
        let title = format!("Files of the case marked as {}s ({})", role.label().to_lowercase(), files.len());
        let mut strip = v_flex().gap_1().p_3().border_t_1().border_color(theme.border).child(div().id("marked-title").test_support().aria_label(title.clone()).text_sm().font_weight(FontWeight::SEMIBOLD).child(title));
        for (ix, file) in files.into_iter().enumerate() {
            let (open, shown) = (file.file.clone(), file.file.clone());
            strip = strip.child(
                h_flex()
                    .id(SharedString::from(format!("marked-{ix}")))
                    .test_support()
                    .aria_label(file.path.clone())
                    .gap_2()
                    .child(div().flex_1().min_w_0().truncate().child(file.path.clone()))
                    .child(div().flex_none().text_xs().text_color(theme.muted_foreground).child(format!("{} · {}", when(Some(&file.modified)), format::size(file.size, FormatLocale::EnGb))))
                    .child(Button::new(SharedString::from(format!("marked-{ix}-open"))).ghost().small().label("Open").on_click(cx.listener(move |this, _, _, cx| {
                        let what = this.model.open_file(Some(&open));
                        this.open(what, cx);
                    })))
                    .child(Button::new(SharedString::from(format!("marked-{ix}-files"))).ghost().small().label("Show in Files").on_click(cx.listener(move |this, _, _, _| {
                        let file = shown.clone();
                        this.run(move |model| model.show_in_files(&file));
                    }))),
            );
        }
        Some(strip)
    }

    fn header(&self, detail: &NodeDetail, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let mut facts = vec![detail.kind.label().to_string()];
        facts.extend(detail.status.clone());
        facts.extend(detail.tags.iter().map(|tag| format!("#{tag}")));
        let item = self.model.selected_item();
        let compact = self.header_compact;
        // Makes the header one line, or opens it again: for every node, and remembered.
        let fold = Button::new("header-fold").ghost().small().label(if compact { "▸" } else { "▾" }).tooltip(if compact { "Show the whole header" } else { "Make the header one line" }).on_click(cx.listener(|this, _, _, cx| {
            this.header_compact = !this.header_compact;
            let _ = worktrail_view::memory::ViewMemory::new(cx.global::<crate::keys::Keys>().store.clone()).save_flag(this.header_compact, HEADER_COMPACT_KEY);
            cx.notify();
        }));
        let mail = self.mail_menu(detail, cx);
        if compact {
            // What the full header lets one change, here only said: the status, the first tags and how many more.
            let mut said: Vec<String> = detail.status.clone().into_iter().filter(|status| !status.is_empty()).collect();
            said.extend(detail.tags.iter().take(3).map(|tag| format!("#{tag}")));
            if detail.tags.len() > 3 {
                said.push(format!("+{}", detail.tags.len() - 3));
            }
            return h_flex()
                .id("header-compact")
                .test_support()
                .aria_label("the header in one line")
                .px_4()
                .py_1()
                .gap_2()
                .border_b_1()
                .border_color(theme.border)
                .child(div().flex_none().text_xs().text_color(theme.muted_foreground).child(detail.kind.label()))
                .child(div().id("node-title").test_support().aria_label(detail.title.clone()).flex_none().max_w(px(360.)).truncate().font_weight(FontWeight::SEMIBOLD).child(detail.title.clone()))
                .child(div().flex_1().min_w_0().truncate().text_sm().text_color(theme.muted_foreground).child(detail.path.clone()))
                .child(h_flex().id("header-facts").test_support().aria_label(said.join(" · ")).flex_none().gap_1().children(said.iter().map(|one| div().px_2().rounded_full().bg(theme.muted).text_xs().child(one.clone()))))
                .child(mail)
                .child(fold)
                .into_any_element();
        }
        v_flex()
            .px_4()
            .py_2()
            .gap_1()
            .border_b_1()
            .border_color(theme.border)
            .child(
                h_flex().justify_between().child(div().id("node-title").test_support().aria_label(detail.title.clone()).min_w_0().truncate().text_xl().font_weight(FontWeight::SEMIBOLD).child(detail.title.clone())).child(
                    h_flex()
                        .flex_none()
                        .gap_1()
                        .child(mail)
                        .child(Button::new("open-elsewhere").ghost().small().label("Open…").tooltip("Open the node's folder elsewhere").dropdown_menu({
                            let id = SharedString::from(detail.id.clone());
                            move |menu, _, _| {
                                let ask = |what: &'static str| -> Box<dyn Action> { Box::new(NodeDo { id: id.clone(), what: what.into() }) };
                                menu.menu("Open in cmux", ask("cmux")).menu("Claude Code", ask("claude")).menu("Show in Finder", ask("finder"))
                            }
                        }))
                        .when_some(item, |row, item| {
                            row.child(Button::new("remove-node").ghost().small().label("Move to Trash…").on_click(cx.listener(move |this, _, _, _| {
                                let item = item.clone();
                                this.run(move |model| model.ask_removal(Some(item)));
                            })))
                        })
                        .child(fold),
                ),
            )
            .child(div().text_sm().text_color(theme.muted_foreground).child(format!("{} · {}", facts.join(" · "), detail.path)))
            .child(
                h_flex()
                    .gap_1()
                    .flex_wrap()
                    .children(NodeKind::ALL.into_iter().map(|kind| {
                        let button = Button::new(SharedString::from(format!("kind-{}", kind.id()))).small().label(kind.label());
                        if kind == detail.kind { button.primary() } else { button.ghost() }.on_click(cx.listener(move |this, _, _, _| {
                            this.run(move |model| {
                                model.set_node(&["--kind".to_string(), kind.id().to_string()]);
                            })
                        }))
                    }))
                    .child(div().w(px(150.)).child(Input::new(&self.status).id("status").small()))
                    .children(detail.tags.iter().enumerate().map(|(ix, tag)| {
                        let gone = tag.clone();
                        Button::new(("untag", ix)).ghost().small().label(format!("#{tag} ×")).on_click(cx.listener(move |this, _, _, _| {
                            let tag = gone.clone();
                            this.run(move |model| {
                                model.set_node(&["--untag".to_string(), tag]);
                            })
                        }))
                    }))
                    .child(div().w(px(110.)).child(Input::new(&self.tag).id("tag").small())),
            )
            .into_any_element()
    }

    fn tabs(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let counts = |tab: DetailTab| match tab {
            DetailTab::Files => self.view.files.len(),
            DetailTab::Documents => self.view.documents.len(),
            DetailTab::Meetings => self.view.meetings.len(),
            DetailTab::Emails => self.view.emails.len(),
            DetailTab::Attachments => self.view.attachments.len(),
            DetailTab::References => self.view.detail.as_ref().map_or(0, |detail| detail.references.outgoing.len() + detail.references.incoming.len()),
            _ => 0,
        };
        let strip = h_flex()
            .track_focus(&self.detail_focus)
            .px_3().gap_1().border_b_1().border_color(theme.border).children(DetailTab::ALL.into_iter().map(|tab| {
            let selected = self.view.tab == tab;
            let count = counts(tab);
            div()
                .id(SharedString::from(format!("tab-{}", tab.id())))
                .test_support()
                .aria_label(tab.label())
                .px_2()
                .py_1()
                .flex()
                .items_baseline()
                .gap_1()
                .border_b_2()
                .border_color(if selected { theme.primary } else { gpui_kit::transparent_black() })
                .when(!selected, |d| d.text_color(theme.muted_foreground))
                // As the Swift app's section buttons: the name at the body's size, the count smaller (`.caption`).
                .child(tab.label().to_string())
                .when(count > 0, |d| d.child(div().text_xs().text_color(theme.muted_foreground).child(count.to_string())))
                .on_click(cx.listener(move |this, _, window, cx| {
                    window.focus(&this.detail_focus, cx);
                    this.shown = None;
                    cx.notify();
                    this.run(move |model| model.set_tab(tab));
                }))
        }));
        let shown = self.view.assistant_placement != AssistantPlacement::Hidden;
        // At a narrow window the toolbar's buttons go under the tabs.
        let strip = strip
            .flex_wrap()
            .child(div().flex_1())
            .child(Button::new("toolbar-assistant").icon(gpui_kit::assets::IconName::Bot).ghost().small().selected(shown).label("Assistant").tooltip("Show or hide the assistant").on_click(cx.listener(|this, _, _, _| this.run(|model| model.toggle_assistant()))))
            .child(Button::new("toolbar-settings").icon(gpui_kit::assets::IconName::Settings).ghost().small().label("Settings").tooltip("Settings").on_click(|_, _, cx| crate::settings::open(cx)));
        // Under the tabs, its own line: the strip is full at a narrow window.
        v_flex().child(strip).children({
            let lists = matches!(self.view.tab, DetailTab::Documents | DetailTab::Meetings | DetailTab::Emails | DetailTab::Attachments);
            let inside = self.view.selection.as_ref().is_some_and(|id| all_nodes(&self.view.roots).iter().any(|node| &node.id == id && !node.children.is_empty()));
            let deep = self.view.include_subnodes;
            (lists && inside).then(|| {
                h_flex().px_3().child(Button::new("include-subnodes").ghost().small().label(format!("{} Include nodes inside", if deep { "☑" } else { "☐" })).on_click(cx.listener(move |this, _, _, _| this.run(move |model| model.set_include_subnodes(!deep)))))
            })
        })
    }

    /// One line of a list: what it is, and beside it what the user needs to tell it from the others.
    #[allow(clippy::too_many_arguments)]
    fn line(&self, id: String, key: String, menu: Vec<(&'static str, &'static str)>, name: String, facts: String, dim: bool, cx: &mut Context<Self>, chosen: impl Fn(&mut Shell, &mut Context<Shell>) + 'static) -> AnyElement {
        let theme = cx.theme();
        let current = self.shown.is_some() && self.shown_row.as_deref() == Some(id.as_str());
        let row = id.clone();
        h_flex()
            .id(SharedString::from(id.clone()))
            .test_support()
            .aria_label(name.clone())
            .px_3()
            .h(px(28.))
            .gap_2()
            .border_b_1()
            .border_color(theme.border)
            .when(current, |row| row.bg(theme.accent))
            .when(dim, |row| row.opacity(0.55))
            .child(div().flex_1().min_w_0().truncate().child(name))
            .child(div().flex_none().text_xs().text_color(theme.muted_foreground).child(facts))
            .on_click(cx.listener(move |this, _, window, cx| {
                // The keys go with the click: Return after it is not the Explorer's.
                window.focus(&this.detail_focus, cx);
                this.shown_row = Some(row.clone());
                chosen(this, cx)
            }))
            .context_menu({
                let list = SharedString::from(id.rsplit_once('-').map_or(id.as_str(), |(list, _)| list).to_string());
                let key = SharedString::from(key);
                let items = menu;
                move |menu, _, _| {
                    // "" between two items is a line.
                    items.iter().fold(menu, |menu, (label, what)| if label.is_empty() { menu.separator() } else { menu.menu(*label, Box::new(RowDo { row: list.clone(), key: key.clone(), what: (*what).into() })) })
                }
            })
            .into_any_element()
    }

    fn list(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let empty = |text: &str| div().p_4().text_color(theme.muted_foreground).child(text.to_string()).into_any_element();
        match self.view.tab {
            DetailTab::Notes => {
                // One entry per dated heading of the notes file, each drawn as Markdown (`NoteEntry` of the Swift app).
                let entries = NoteEntry::parse(&self.view.notes);
                let mut list = v_flex().gap_3();
                if entries.is_empty() {
                    list = list.child(v_flex().id("notes-none").test_support().aria_label("No notes yet").gap_1().child(div().font_weight(FontWeight::SEMIBOLD).child("No notes yet")).child(div().text_sm().text_color(theme.muted_foreground).child("Each note is saved with its date in the node's notes.md.")));
                }
                for (ix, entry) in entries.into_iter().enumerate() {
                    list = list.child(
                        v_flex()
                            .id(SharedString::from(format!("note-entry-{ix}")))
                            .test_support()
                            .aria_label(format!("{} · {}", entry.heading, entry.text))
                            .gap_1()
                            .pb_2()
                            .border_b_1()
                            .border_color(theme.border)
                            .when(!entry.heading.is_empty(), |card| card.child(div().text_xs().font_weight(FontWeight::SEMIBOLD).text_color(theme.muted_foreground).child(entry.heading.clone())))
                            .child(crate::markdown::view(SharedString::from(format!("note-text-{ix}")), entry.text)),
                    );
                }
                let empty = self.note.read(cx).value().trim().is_empty();
                v_flex()
                    .p_4()
                    .gap_3()
                    .child(list)
                    .child(
                        v_flex()
                            .gap_2()
                            .child(div().id("note").test_support().aria_label("A note about this node").on_click(cx.listener(|this, _, window, cx| this.note.update(cx, |field, cx| field.focus(window, cx)))).child(Textarea::new(&self.note)))
                            .child(h_flex().justify_end().child(Button::new("add-note").icon(gpui_kit::assets::IconName::SquarePen).primary().label("Add Note").disabled(empty).on_click(cx.listener(|this, _, window, cx| this.add_note(window, cx))))),
                    )
                    .into_any_element()
            }
            DetailTab::Files => self.files_tab(cx),
            DetailTab::Documents => self.documents_tab(cx),
            DetailTab::Meetings => v_flex().child(self.meetings_tab(cx)).children(self.marked_files(FileRole::Meeting, cx)).into_any_element(),
            DetailTab::Emails => v_flex().child(self.emails_tab(cx)).children(self.marked_files(FileRole::Email, cx)).into_any_element(),
            DetailTab::Attachments => v_flex().child(self.attachments_tab(cx)).children(self.marked_files(FileRole::Attachment, cx)).into_any_element(),
            DetailTab::References => {
                let Some(detail) = &self.view.detail else { return empty("") };
                if detail.references.outgoing.is_empty() && detail.references.incoming.is_empty() {
                    return v_flex()
                        .p_4()
                        .gap_2()
                        .child(div().text_color(theme.muted_foreground).child("This node refers to no other, and no other refers to it."))
                        .child(h_flex().child(Button::new("add-reference").icon(gpui_kit::assets::IconName::Link).small().label("Add Reference…").on_click(cx.listener(|this, _, _, _| this.run(|model| model.set_sheet(Some(ActiveSheet::AddReference)))))))
                        .into_any_element();
                }
                let to = detail.references.outgoing.iter().enumerate().map(|(ix, reference)| {
                    let id = reference.id().to_string();
                    // The − beside it takes the reference away (asked first, as from its menu).
                    let minus = Button::new(SharedString::from(format!("reference-to-{ix}-remove")))
                        .icon(gpui_kit::assets::IconName::Minus)
                        .small()
                        .ghost()
                        .on_click({
                            let key = SharedString::from(id.clone());
                            cx.listener(move |this, _, _, cx| this.row_do(&RowDo { row: "reference-to".into(), key: key.clone(), what: "remove".into() }, cx))
                        });
                    h_flex().child(div().flex_1().min_w_0().child(self.line(format!("reference-to-{ix}"), reference.id().to_string(), vec![("Go to the Node", "go"), ("", ""), ("Remove the Reference", "remove")], format!("→ {}", reference.to.title.clone().unwrap_or_else(|| "A node that no longer exists".to_string())), reference.note.clone().unwrap_or_default(), false, cx, move |this, _| {
                        let id = id.clone();
                        this.run(move |model| model.reveal(&id));
                    }))).child(div().px_1().child(minus)).into_any_element()
                }).collect::<Vec<_>>();
                let from = detail.references.incoming.iter().enumerate().map(|(ix, reference)| {
                    let id = reference.id().to_string();
                    self.line(format!("reference-from-{ix}"), reference.id().to_string(), vec![("Go to the Node", "go")], format!("← {}", reference.from.title), reference.note.clone().unwrap_or_default(), false, cx, move |this, _| {
                        let id = id.clone();
                        this.run(move |model| model.reveal(&id));
                    })
                }).collect::<Vec<_>>();
                v_flex()
                    .child(h_flex().px_3().py_1().child(Button::new("add-reference").icon(gpui_kit::assets::IconName::Link).small().label("Add Reference…").on_click(cx.listener(|this, _, _, _| this.run(|model| model.set_sheet(Some(ActiveSheet::AddReference)))))))
                    .when(!to.is_empty(), |list| list.child(div().px_3().pt_2().text_xs().font_weight(FontWeight::SEMIBOLD).text_color(theme.muted_foreground).child("Refers to")))
                    .children(to)
                    .when(!from.is_empty(), |list| list.child(div().px_3().pt_2().text_xs().font_weight(FontWeight::SEMIBOLD).text_color(theme.muted_foreground).child("Referred to by")))
                    .children(from)
                    .into_any_element()
            }
            DetailTab::Workstreams | DetailTab::Story => empty(""),
        }
    }

    /// Above an email's text: who wrote it and to whom, when, the user's note, its attachments, and what can be done
    /// with the saved copy.
    fn email_card(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let key = self.shown_email.as_ref()?;
        let email = self.view.emails.iter().find(|email| &email.id() == key)?.clone();
        // Only above its own text: whatever else came to be shown has no card.
        let body = Path::new(&email.folder).join(&email.body).to_string_lossy().into_owned();
        if self.shown.is_none() || self.shown_file.as_deref() != Some(body.as_str()) {
            return None;
        }
        Some(self.email_card_for(&email, cx))
    }

    /// An email's card: who, to whom, when, its note, its attachments, and what can be done with it.
    pub(crate) fn email_card_for(&self, email: &SavedEmail, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let email = email.clone();
        let people = |people: &[Person]| people.iter().map(Person::display).collect::<Vec<_>>().join(", ");
        let from = email.from.as_ref().map(Person::display).unwrap_or_default();
        let mut facts = vec![format!("From: {from}"), format!("To: {}", people(&email.to))];
        if !email.cc.is_empty() {
            facts.push(format!("Cc: {}", people(&email.cc)));
        }
        facts.push(when(email.sent.as_deref()));
        if email.meeting_request == Some(true) {
            facts.push("An invitation".to_string());
        }
        if email.is_hidden() {
            facts.push("Hidden".to_string());
        }
        let said = facts.join(" · ");
        let do_row = |what: &'static str| RowDo { row: "email".into(), key: email.id().into(), what: what.into() };
        let button = |id: &'static str, label: &'static str, what: &'static str, cx: &mut Context<Self>| {
            let action = do_row(what);
            Button::new(id).when_some(crate::icons::for_button(id), |button, icon| button.icon(icon)).ghost().small().label(label).on_click(cx.listener(move |this, _, _, cx| this.row_do(&action, cx)))
        };
        let link = email.web_link.clone();

            v_flex()
                .id("email-card")
                .test_support()
                .aria_label(said.clone())
                .px_3()
                .py_2()
                .gap_1()
                .border_b_1()
                .border_color(theme.border)
                .child(div().text_sm().text_color(theme.muted_foreground).child(said))
                .children(email.note.as_ref().map(|note| div().id("email-note").text_sm().child(format!("Note: {note}"))))
                .when(!email.attachments.is_empty(), |card| {
                    card.child(h_flex().gap_1().flex_wrap().children(email.attachments.iter().enumerate().map(|(ix, attachment)| {
                        let (name, file) = (attachment.name.clone(), attachment.file.clone());
                        let label = format!("{} · {}", attachment.name, format::size(attachment.size, FormatLocale::EnGb));
                        // One that was not saved, or was removed, has no file: it is named and cannot be opened.
                        let menu_file = file.clone().unwrap_or_default();
                        let noted = attachment.note.is_some();
                        // A click opens it in its program, as the Swift app's card does.
                        let _ = &name;
                        Button::new(("email-attachment", ix)).small().icon(IconName::Paperclip).label(label).disabled(file.is_none()).on_click(cx.listener(move |this, _, _, cx| {
                            if let Some(file) = &file {
                                let what = this.model.open_file(Some(file));
                                this.open(what, cx);
                            }
                        }))
                        // The same items as the attachment's row in Attachments.
                        .context_menu(move |menu, _, _| {
                            if menu_file.is_empty() {
                                return menu;
                            }
                            menu.menu(if noted { "Edit Note…" } else { "Add Note…" }, Box::new(RowDo { row: "attachment".into(), key: menu_file.clone().into(), what: "note".into() }))
                                .menu("Move to Trash…", Box::new(RowDo { row: "attachment".into(), key: menu_file.clone().into(), what: "trash".into() }))
                        })
                    })))
                })
                .child(
                    h_flex()
                        .gap_1()
                        .flex_wrap()
                        .when(link.is_some(), |row| {
                            row.child(Button::new("email-outlook").icon(gpui_kit::assets::IconName::ExternalLink).ghost().small().label("Open in Outlook").on_click(cx.listener(move |this, _, _, cx| {
                                let what = this.model.open_link(link.as_deref());
                                this.open(what, cx);
                            })))
                        })
                        .child(button("email-finder", "Show in Finder", "finder", cx))
                        .child(button("email-note-edit", "Note…", "note", cx))
                        .child(button("email-hide", if email.is_hidden() { "Show Again" } else { "Hide" }, if email.is_hidden() { "show" } else { "hide" }, cx))
                        .child(button("email-clean", "Clean Disclaimers…", "clean", cx))
                        .when(email.cleaned.is_some(), |row| row.child(button("email-restore", "Restore Original Text", "restore", cx)))
                        .child(button("email-trash", "Move to Trash…", "trash", cx)),
                )
                .into_any_element()

    }

    /// Above a paged document: Pages or the system's program; above an HTML file: Page or Source, and its scripts.
    fn viewer_modes(&self, cx: &mut Context<Self>) -> Option<Div> {
        let theme = cx.theme().clone();
        let file = self.shown_file.clone()?;
        let kind = extension(&file);
        let store = cx.global::<crate::keys::Keys>().store();
        let line = || h_flex().gap_1().px_3().py_1().border_b_1().border_color(theme.border);
        let choose = |id: &'static str, label: &'static str, on: bool, act: fn(&mut Shell, &mut Context<Shell>), cx: &mut Context<Self>| Button::new(id).ghost().small().selected(on).label(label).on_click(cx.listener(move |this, _, _, cx| act(this, cx)));
        if PAGED.contains(&kind.as_str()) {
            let quick = store.flag(QUICK_LOOK_KEY).unwrap_or(false);
            return Some(line().child(choose("viewer-pages", "Pages", !quick, |this, cx| this.set_quick_look(false, cx), cx)).child(choose("viewer-quicklook", "Quick Look", quick, |this, cx| this.set_quick_look(true, cx), cx)));
        }
        if matches!(self.shown, Some(Shown::Html { .. })) {
            let scripts = store.flag(SCRIPTS_KEY).unwrap_or(true);
            return Some(
                line()
                    .child(choose("viewer-page", "Page", !self.html_source, |this, cx| this.set_html_source(false, cx), cx))
                    .child(choose("viewer-source", "Source", self.html_source, |this, cx| this.set_html_source(true, cx), cx))
                    .child(div().flex_1())
                    .child(Button::new("viewer-scripts").ghost().small().label(format!("{} Run its scripts", if scripts { "☑" } else { "☐" })).disabled(self.html_source).on_click(cx.listener(move |this, _, _, cx| {
                        let _ = cx.global::<crate::keys::Keys>().store().put(SCRIPTS_KEY, StoredValue::Flag(!scripts));
                        // The page is made again with or without them.
                        this.drop_viewer_page(cx);
                        cx.notify();
                    }))),
            );
        }
        None
    }

    /// Pages or the system's program, for every paged document (kept in the preferences); the one shown is read again.
    fn set_quick_look(&mut self, on: bool, cx: &mut Context<Self>) {
        let _ = cx.global::<crate::keys::Keys>().store().put(QUICK_LOOK_KEY, StoredValue::Flag(on));
        if let (Some(shown), Some(file)) = (&self.shown, self.shown_file.clone()) {
            let title = shown.title().to_string();
            self.show_file(title, file, cx);
        }
    }

    fn set_html_source(&mut self, source: bool, cx: &mut Context<Self>) {
        self.html_source = source;
        cx.notify();
    }

    fn drop_viewer_page(&mut self, cx: &mut Context<Self>) {
        if let Some((_, _, page)) = self.viewer_page.take() {
            page.web.update(cx, |web, _| web.hide());
        }
    }

    /// An HTML file: its source as text, or the page in the guarded view, made when it is first shown.
    fn html_view(&mut self, path: &str, source: &Arc<TextContent>, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        if self.html_source {
            let cut = source.is_cut();
            return div().id("html-source").test_support().aria_label(source.shown.clone()).p_4().size_full().overflow_y_scroll().font_family("Menlo").text_sm().when(cut, |d| d.child(div().text_color(theme.muted_foreground).child("This file is very long: its start is shown."))).child(source.shown.clone()).into_any_element();
        }
        let scripts = cx.global::<crate::keys::Keys>().store().flag(SCRIPTS_KEY).unwrap_or(true);
        if self.viewer_page.as_ref().is_none_or(|(file, with, _)| file != path || *with != scripts) {
            self.drop_viewer_page(cx);
            match Page::open_with(path, "", scripts, window, cx) {
                Ok(page) => self.viewer_page = Some((path.to_string(), scripts, page)),
                Err(message) => return div().id("html-problem").test_support().aria_label(message.clone()).p_4().text_color(theme.danger).child(message).into_any_element(),
            }
        }
        match &self.viewer_page {
            Some((_, _, page)) if page.problem.is_some() => {
                let message = page.problem.clone().unwrap_or_default();
                div().id("html-problem").test_support().aria_label(message.clone()).p_4().text_color(theme.danger).child(message).into_any_element()
            }
            Some((_, _, page)) => div().id("html-page").test_support().aria_label("The page").size_full().child(page.web.clone()).into_any_element(),
            None => div().into_any_element(),
        }
    }

    /// Whether the text on screen is an email's saved text (its card above it).
    fn email_shown_here(&self) -> bool {
        let Some(key) = &self.shown_email else { return false };
        self.view.emails.iter().any(|email| &email.id() == key && self.shown_file.as_deref() == Some(Path::new(&email.folder).join(&email.body).to_string_lossy().as_ref()))
    }

    /// An email's text as the reader of Emails shows it: the meeting it is about, the sender's own text with its
    /// links, and what it quotes folded under it, indented by depth.
    fn email_text(&self, whole: &str, cx: &mut Context<Self>) -> AnyElement {
        let email = self.shown_email.as_ref().and_then(|key| self.view.emails.iter().find(|email| &email.id() == key)).cloned();
        self.email_body(email, whole, "", true, cx)
    }

    /// An email's text as the reader of Emails shows it: the meeting it is about, the sender's own text with its
    /// links, and what it quotes folded under it, indented by depth. `suffix` tells apart the ids of the messages of
    /// one conversation; `alone`: it has the viewer to itself (and scrolls there).
    pub(crate) fn email_body(&self, email: Option<SavedEmail>, whole: &str, suffix: &str, alone: bool, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let quote_key = email.as_ref().map(|email| email.id()).unwrap_or_default();
        // body.md starts with the headers the card shows; the text follows the first rule.
        let text = whole.split_once("\n---\n").map_or(whole, |(_, rest)| rest).trim();
        let segments = EmailBody::segments(text);
        let own: String = segments.iter().filter(|segment| segment.level == 0).map(|segment| segment.text.clone()).collect::<Vec<_>>().join("\n\n");
        let (meeting, rest) = EmailMeeting::extract(&own);
        let invitation = email.as_ref().is_some_and(|email| email.meeting_request == Some(true));
        let mut body = v_flex().id(SharedString::from(format!("email-text{suffix}"))).test_support().aria_label("The email's text").gap_3().when(alone, |body| body.p_4().size_full().overflow_y_scroll());
        if invitation || meeting.is_some() {
            let meeting = meeting.unwrap_or_default();
            let join = meeting.join.as_ref().map(|url| url.absolute_string().to_string());
            let mut lines = vec![];
            for (name, value) in [("When", &meeting.when), ("Where", &meeting.location), ("Meeting ID", &meeting.meeting_id), ("Passcode", &meeting.passcode), ("By phone", &meeting.dial_in)] {
                if let Some(value) = value {
                    lines.push((name, value.clone()));
                }
            }
            let title = format!("{}{}", if invitation { "Meeting invitation" } else { "Meeting" }, meeting.service.as_ref().map(|service| format!(" · {service}")).unwrap_or_default());
            let said = std::iter::once(title.clone()).chain(lines.iter().map(|(name, value)| format!("{name}: {value}"))).collect::<Vec<_>>().join(" · ");
            let mut card = v_flex()
                .id(SharedString::from(format!("meeting-card{suffix}")))
                .test_support()
                .aria_label(said)
                .gap_1()
                .p_2()
                .rounded_md()
                .border_1()
                .border_color(theme.primary.opacity(0.3))
                .bg(theme.primary.opacity(0.07))
                .child(h_flex().gap_2().child(div().flex_1().font_weight(FontWeight::SEMIBOLD).child(title)).when_some(join, |row, join| {
                    row.child(Button::new(SharedString::from(format!("meeting-join{suffix}"))).small().label("Join").tooltip(join.clone()).on_click(cx.listener(move |this, _, _, cx| {
                        let what = this.model.open_link(Some(&join));
                        this.open(what, cx);
                    })))
                }))
                .children(lines.into_iter().map(|(name, value)| h_flex().gap_2().text_sm().child(div().w(px(80.)).flex_none().text_color(theme.muted_foreground).child(name)).child(div().flex_1().min_w_0().child(value))));
            if meeting.when.is_none() && invitation {
                card = card.child(div().text_xs().text_color(theme.muted_foreground).child("The date and time are in the invitation in Outlook; the mailbox does not give them with the message."));
            }
            body = body.child(card);
        }
        if !rest.is_empty() {
            body = body.child(self.linked_text(&format!("email-own{suffix}"), &rest, None, cx));
        }
        let quoted: Vec<_> = segments.into_iter().filter(|segment| segment.level > 0).collect();
        if !quoted.is_empty() {
            let shown = self.quotes_shown.contains(&quote_key);
            body = body.child(h_flex().child(Button::new(SharedString::from(format!("email-quoted{suffix}"))).link().small().label(if shown { "Hide the earlier messages it quotes" } else { "Show the earlier messages it quotes" }).on_click(cx.listener({ let quote_key = quote_key.clone(); move |this, _, _, cx| {
                if !this.quotes_shown.remove(&quote_key) {
                    this.quotes_shown.insert(quote_key.clone());
                }
                cx.notify();
            }}))));
            if shown {
                for (ix, segment) in quoted.iter().enumerate() {
                    // One bar per depth of quoting.
                    let bars = h_flex().flex_none().gap(px(11.)).children((0..segment.level.min(8)).map(|_| div().w(px(3.)).h_full().bg(theme.border)));
                    body = body.child(h_flex().items_stretch().gap_2().child(bars).child(div().flex_1().min_w_0().text_color(theme.muted_foreground).child(self.linked_text(&format!("email-quote{suffix}-{ix}"), &segment.text, Some(segment.level), cx))));
                }
            }
        }
        body.into_any_element()
    }

    /// Text with the links Outlook leaves in it ("label<address>") as words that open their address.
    fn linked_text(&self, id: &str, text: &str, level: Option<usize>, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let runs = EmailLinks::attributed(text);
        let said = runs.iter().map(|run| run.text.clone()).collect::<String>();
        let mut paragraph = h_flex().id(SharedString::from(id.to_string())).test_support().aria_label(format!("{}{said}", level.map(|level| format!("[{level}] ")).unwrap_or_default())).flex_wrap().items_start();
        for (ix, run) in runs.into_iter().enumerate() {
            match run.link {
                Some(url) => {
                    let address = url.absolute_string().to_string();
                    paragraph = paragraph.child(div().id(SharedString::from(format!("{id}-link-{ix}"))).test_support().aria_label(address.clone()).text_color(theme.primary).underline().cursor_pointer().child(run.text).on_click(cx.listener(move |this, _, _, cx| {
                        let what = this.model.open_link(Some(&address));
                        this.open(what, cx);
                    })));
                }
                // Line ends stay line ends.
                None => {
                    for (n, line) in run.text.split('\n').enumerate() {
                        if n > 0 {
                            paragraph = paragraph.child(div().w_full());
                        }
                        if !line.is_empty() {
                            paragraph = paragraph.child(div().child(line.to_string()));
                        }
                    }
                }
            }
        }
        paragraph.into_any_element()
    }

    /// What is beside the list, with the button that closes the list or opens it again (upstream's `SplitPanes.fold`):
    /// a chevron at the top of the divider whether or not something is shown, and with the list closed a narrow strip
    /// holding it, so that the list can always be brought back.
    /// Puts the Project Explorer away or brings it back (its hot key, View ▸ Show / Hide Project Explorer, and its
    /// button); that it is away is kept.
    fn toggle_explorer(&mut self, cx: &mut Context<Self>) {
        self.explorer_hidden = !self.explorer_hidden;
        let _ = worktrail_view::memory::ViewMemory::new(cx.global::<crate::keys::Keys>().store.clone()).save_flag(self.explorer_hidden, EXPLORER_HIDDEN_KEY);
        cx.notify();
    }

    fn beside_list(&self, viewer: AnyElement, collapsible: bool, closed: bool, cx: &mut Context<Self>) -> AnyElement {
        if !collapsible {
            return viewer;
        }
        let fold = fold_button(
            "list-toggle",
            if closed { "Show the list" } else { "Hide the list" },
            closed,
            cx.listener(|this, _, _, cx| {
                let _ = this.split().toggle_closed(&cx.global::<crate::keys::Keys>().store());
                cx.notify();
            }),
            cx,
        );
        if closed {
            h_flex()
                .size_full()
                .child(v_flex().w(px(22.)).h_full().flex_none().items_center().pt(px(4.)).child(fold))
                .child(div().flex_1().min_w_0().h_full().child(viewer))
                .into_any_element()
        } else {
            // Centred on the splitter line: half over the list, half over what is beside it.
            // Painted after the splitter, which would otherwise draw its line over it and take its clicks.
            div().relative().size_full().child(viewer).child(deferred(div().absolute().top(px(4.)).left(px(-8.)).child(fold)).with_priority(1)).into_any_element()
        }
    }

    fn viewer(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let theme = cx.theme().clone();
        let shown = self.shown.clone()?;
        let title = shown.title().to_string();
        let body = match &shown {
            Shown::Loading(_) if self.shown_file.as_deref().is_some_and(|file| PAGED.contains(&extension(file).as_str())) => h_flex().id("viewer-making").test_support().aria_label("Making the pages…").p_4().gap_2().text_color(theme.muted_foreground).child(Spinner::new().small()).child("Making the pages…").into_any_element(),
            Shown::Html { path, source, .. } => self.html_view(path, source, window, cx),
            Shown::Unpaged { path, message, .. } => {
                let path = path.clone();
                v_flex().p_4().gap_2().child(div().id("viewer-unpaged").test_support().aria_label(message.clone()).text_color(theme.warning).child(message.clone())).child(h_flex().child(Button::new("open-other").label("Open").on_click(cx.listener(move |this, _, _, cx| {
                    let what = this.model.open_file(Some(&path));
                    this.open(what, cx);
                })))).into_any_element()
            }
            Shown::Loading(_) => h_flex().p_4().gap_2().text_color(theme.muted_foreground).child(Spinner::new().small()).child("Reading…").into_any_element(),
            Shown::Problem { message, .. } => div().p_4().text_color(theme.danger).child(message.clone()).into_any_element(),
            Shown::Other { path, .. } => {
                let path = path.clone();
                v_flex().p_4().gap_2().child("This kind of file is not shown here.").child(Button::new("open-other").label("Open").on_click(cx.listener(move |this, _, _, cx| {
                    let what = this.model.open_file(Some(&path));
                    this.open(what, cx);
                }))).into_any_element()
            }
            Shown::Picture { path, ratio, .. } => {
                let view = self.pages_scroll.bounds();
                let wide = if view.size.width > px(40.) { view.size.width - px(24.) } else { px(560.) };
                cx.on_next_frame(window, |_, _, cx| cx.notify());
                div().id("picture").p_3().size_full().overflow_y_scroll().track_scroll(&self.pages_scroll).child(img(path.clone()).w(wide).h(wide / *ratio)).into_any_element()
            }
            Shown::Text { content, .. } if self.email_shown_here() => self.email_text(&content.text, cx),
            // A Markdown file is drawn a piece at a time, only where it is seen: drawn whole, a file of megabytes kept
            // the processor busy for as long as it was shown.
            Shown::Text { content, .. } if content.blocks.is_some() => {
                let file = self.shown_file.clone().unwrap_or_default();
                if self.markdown_list.as_ref().is_none_or(|(of, _, _)| of != &file) {
                    let pieces: Arc<Vec<SharedString>> = Arc::new(worktrail_view::markup::markdown_pieces(&content.text, 4_000).into_iter().map(SharedString::from).collect());
                    self.markdown_list = Some((file, ListState::new(pieces.len(), ListAlignment::Top, px(800.)), pieces));
                }
                let (_, state, pieces) = self.markdown_list.clone().expect("made above");
                div()
                    .id("text")
                    .test_support()
                    .aria_label(format!("{} pieces", pieces.len()))
                    .size_full()
                    .px_4()
                    .child(list(state, move |ix, _, _| div().py_1().child(crate::markdown::view(SharedString::from(format!("markdown-piece-{ix}")), pieces[ix].clone())).into_any_element()).size_full())
                    .into_any_element()
            }
            Shown::Text { content, plain, .. } => {
                let cut = content.is_cut();
                let inner = match &content.blocks {
                    // Drawn by the kit's Markdown view: marks inside a line, links and code as Markdown means them.
                    Some(_) => div().child(crate::markdown::view("markdown-file", content.shown.clone())),
                    None => div().font_family(if *plain { ".SystemUIFont" } else { "Menlo" }).text_sm().child(content.shown.clone()),
                };
                div().id("text").p_4().size_full().overflow_y_scroll().when(cut, |d| d.child(div().text_color(theme.muted_foreground).child("This file is very long: its start is shown."))).child(inner).into_any_element()
            }
            Shown::Pages { pages, .. } => {
                // The page that holds the middle of what is seen: known after a frame, so it is looked at again while
                // the view scrolls.
                let view = self.pages_scroll.bounds();
                let middle = view.origin.y + view.size.height / 2. - self.pages_scroll.offset().y;
                let now = (0..pages.len()).find(|ix| self.pages_scroll.bounds_for_item(*ix).is_some_and(|item| item.origin.y <= middle && middle < item.origin.y + item.size.height)).map_or(0, |ix| ix + 1);
                if now != self.page_in_view {
                    self.page_in_view = now;
                    cx.notify();
                }
                cx.on_next_frame(window, |_, _, cx| cx.notify());
                // A picture has no size of its own until it is loaded: each page gets the width there is and the
                // height its proportions give. The width is known after the first frame.
                let wide = if view.size.width > px(40.) { view.size.width - px(16.) } else { px(560.) };
                div()
                    .id("pages")
                    .size_full()
                    .overflow_y_scroll()
                    .track_scroll(&self.pages_scroll)
                    .bg(theme.muted)
                    .children(pages.iter().enumerate().map(|(ix, (page, ratio))| div().id(("page", ix)).p_2().child(img(page.clone()).w(wide).h(wide / *ratio))))
                    .into_any_element()
            }
        };
        let page = match &shown {
            Shown::Pages { pages, .. } if self.page_in_view > 0 => format!("Page {} of {}", self.page_in_view, pages.len()),
            _ => String::new(),
        };
        Some(
            v_flex()
                .flex_1()
                .min_w_0()
                .h_full()
                .border_l_1()
                .border_color(theme.border)
                .child(
                    h_flex().h(px(30.)).pl(px(FOLD_ROOM)).pr_3().gap_2().border_b_1().border_color(theme.border).child(div().id("shown-title").test_support().aria_label(title.clone()).flex_1().min_w_0().truncate().font_weight(FontWeight::SEMIBOLD).child(title)).child(div().id("page-in-view").test_support().aria_label(page.clone()).text_xs().text_color(theme.muted_foreground).child(page)).child(
                        Button::new("close-shown").icon(gpui_kit::assets::IconName::Close).ghost().small().label("Close").on_click(cx.listener(|this, _, _, cx| {
                            this.shown = None;
                            if this.view.story_email.is_some() {
                                this.run(|model| model.close_story_email());
                            }
                            cx.notify();
                        })),
                    ),
                )
                .children(self.story_nav(cx))
                .children(self.viewer_modes(cx))
                .children(self.email_card(cx))
                .children(self.pane_head(cx))
                .child(div().flex_1().min_h_0().child(body))
                .into_any_element(),
        )
    }

    fn start_screen(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let theme = cx.theme();
        if let Some(problem) = &self.view.config_error {
            return Some(
                v_flex()
                    .id("not-configured")
                    .size_full()
                    .items_center()
                    .justify_center()
                    .gap_3()
                    .child(div().text_xl().child("WorkTrail is not configured"))
                    .child(div().id("not-configured-problem").test_support().aria_label(problem.clone()).max_w(px(640.)).text_color(theme.muted_foreground).child(problem.clone()))
                    .child(
                        h_flex()
                            .gap_2()
                            .child(Button::new("configure").primary().label("Open Settings…").on_click(|_, window, cx| window.dispatch_action(Box::new(crate::keys::OpenSettings), cx)))
                            .child(Button::new("try-again").label("Try Again").on_click(cx.listener(|this, _, _, _| this.run(|model| model.start())))),
                    )
                    .into_any_element(),
            );
        }
        if let Some(message) = &self.view.needs_root {
            return Some(
                v_flex()
                    .id("needs-root")
                    .size_full()
                    .items_center()
                    .justify_center()
                    .gap_3()
                    .child(div().text_xl().child("Choose the folder that holds your projects"))
                    .child(div().max_w(px(640.)).text_color(theme.muted_foreground).child(message.clone()))
                    .child(Button::new("choose-root").primary().label("Choose Folder…").on_click(cx.listener(|this, _, _, cx| this.choose_root(cx))))
                    .into_any_element(),
            );
        }
        if self.view.needs_init {
            return Some(
                v_flex()
                    .id("needs-init")
                    .size_full()
                    .items_center()
                    .justify_center()
                    .gap_3()
                    .child(div().text_xl().child("This folder is not a tree yet"))
                    .child(div().text_color(theme.muted_foreground).child(self.view.root_path.clone()))
                    .child(div().max_w(px(640.)).text_sm().text_color(theme.muted_foreground).child("Add folders from anywhere on disk as its project collections, choose among the folders it holds, or start with an empty tree."))
                    .child(
                        h_flex()
                            .gap_2()
                            .child(Button::new("init-collections").primary().label("Add Project Collections From Disk…").on_click(cx.listener(|this, _, _, cx| this.choose_top_folders(cx))))
                            .child(Button::new("init-folders").label("Choose From Its Folders…").on_click(cx.listener(|this, _, _, _| this.run(|model| model.set_sheet(Some(ActiveSheet::Adopt))))))
                            .child(Button::new("create-root").label("Start Empty").on_click(cx.listener(|this, _, _, _| {
                                this.run(|model| {
                                    model.create_root();
                                })
                            })))
                            .child(Button::new("other-root").label("Another Folder…").on_click(cx.listener(|this, _, _, cx| this.choose_root(cx)))),
                    )
                    .into_any_element(),
            );
        }
        None
    }

    /// The question in front of everything else, with its two answers.
    fn confirmation(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let theme = cx.theme();
        let (title, message, yes) = match self.question()? {
            Question::Remove(item) => (format!("Move “{}” to the trash?", item.title), "The node and everything under it go to the tree's .trash folder. Nothing is erased.".to_string(), "Move to Trash"),
            Question::SyncedRoot(root) => (format!("This folder is synced by {}", root.service), format!("{}\n\nThe tree holds copies of work correspondence. Use a synced folder only if that is what you decided.", root.path), "Use It Anyway"),
            Question::SyncedTop(top) => ("Some of these folders are synced".to_string(), format!("{}\n\nThe tree holds copies of work correspondence. Add synced folders only if that is what you decided.", top.synced.join("\n")), "Add Them Anyway"),
            Question::Trash(request) => (request.title(), request.message(), "Move to Trash"),
            Question::Files(files) => (
                match files.as_slice() {
                    [one] => format!("Move “{}” to the trash?", one.name),
                    many => format!("Move {} files and folders to the trash?", many.len()),
                },
                "They go to the tree's .trash folder. Nothing is erased.".to_string(),
                "Move to Trash",
            ),
            Question::Recording(meeting) => ("Move the recording into this node’s folder?".to_string(), format!("“{}” leaves the meetings folder and is kept in the node, whole and unchanged. It can be moved back.", meeting.name()), "Move"),
            Question::Folder(folder) => (format!("Remove the folder “{}”?", folder.name), "What is in it goes to the folder above it. Nothing is deleted.".to_string(), "Remove Folder"),
        };
        Some(
            div()
                .id("confirmation")
                .absolute()
                .inset_0()
                .flex()
                .items_center()
                .justify_center()
                .bg(gpui_kit::black().opacity(0.35))
                .occlude()
                .child(
                    v_flex()
                        .w(px(440.))
                        .p_4()
                        .gap_3()
                        .rounded_lg()
                        .border_1()
                        .border_color(theme.border)
                        .bg(theme.background)
                        .shadow_lg()
                        .child(div().id("confirmation-title").test_support().aria_label(title.clone()).font_weight(FontWeight::SEMIBOLD).child(title))
                        .child(div().id("confirmation-message").test_support().aria_label(message.clone()).text_sm().text_color(theme.muted_foreground).child(message))
                        .child(
                            h_flex()
                                .justify_end()
                                .gap_2()
                                .child(Button::new("confirmation-no").label("Cancel").on_click(cx.listener(|this, _, _, _| this.answer(false))))
                                .child(Button::new("confirmation-yes").primary().label(yes).on_click(cx.listener(|this, _, _, _| this.answer(true)))),
                        ),
                )
                .into_any_element(),
        )
    }
}

impl Render for Shell {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        self.sync_form(window, cx);
        // The Project Explorer is away only while a node is shown: with none there would be nothing in the window
        // to hold the keys. And the keys never rest in a list that is not drawn, or the window would hear nothing.
        let away = self.explorer_hidden && self.view.selection.is_some();
        if away && self.explorer_focus.is_focused(window) {
            window.focus(&self.detail_focus, cx);
        }
        // A file or a document that left its list (a new name, the trash) is not left standing in the viewer.
        if let (Some(_), Some(file)) = (&self.shown, &self.shown_file) {
            let gone = match self.view.tab {
                DetailTab::Files => !self.view.files.iter().any(|one| &one.file == file),
                DetailTab::Documents => !self.view.documents.iter().any(|one| &one.file == file),
                _ => false,
            };
            if gone {
                self.shown = None;
                self.shown_file = None;
            }
        }
        // An email that left the list (to the trash) is not left standing in the viewer.
        if self.shown_email.as_ref().is_some_and(|key| !self.view.emails.iter().any(|email| &email.id() == key)) {
            self.shown_email = None;
            self.shown = None;
        }
        self.sync_header(window, cx);
        self.sync_lists(cx);
        self.sync_viewing();
        // With the assistant in its panel the window is at least 1300 wide, as the Swift app's (900 without it).
        if self.view.assistant_placement == AssistantPlacement::Panel && !window.is_fullscreen() {
            let now = window.viewport_size();
            if now.width < px(1300.) {
                window.resize(size(px(1300.), now.height));
            }
        }
        // The menus are those of the main window in front.
        if window.is_window_active() {
            let state = self.menu_state(cx);
            crate::keys::menus_for(state, cx);
        }
        // The row asked for was brought into view while the last frame was drawn: once is enough.
        // A row that is never drawn (its tab was left, a filter hides it) is given up after a few frames, so that the
        // window does not draw itself again for ever.
        if self.lists.revealed.replace(false) || self.lists.reveal_tries > 10 {
            self.lists.reveal = None;
            self.lists.reveal_tries = 0;
        } else if self.lists.reveal.is_some() {
            self.lists.reveal_tries += 1;
            cx.on_next_frame(window, |_, _, cx| cx.notify());
        }
        self.sync_changes(cx);
        let named = self.window_title();
        if named != self.titled {
            window.set_window_title(&named);
            self.titled = named;
        }
        let filling = self.form.is_some();
        let asking = self.question().is_some() || filling;
        if self.question().is_some() && !self.was_asking {
            // A field that had the keys would take Return for itself.
            self.before = window.focused(cx);
            window.focus(&self.explorer_focus, cx);
        }
        if self.question().is_none() && self.was_asking {
            // The keys go back where they were: Return after an answer must not rename a node.
            match self.before.take() {
                Some(before) => window.focus(&before, cx),
                // Nothing had the keys: the Explorer takes them, so that the hot keys still reach the window.
                None => window.focus(&self.explorer_focus, cx),
            }
        }
        self.was_asking = self.question().is_some();
        self.place_page(asking, cx);
        let content = match self.start_screen(cx) {
            Some(screen) => screen,
            None => {
                let detail = match self.view.detail.clone() {
                    None if self.rows.is_empty() => v_flex()
                        .id("empty-tree")
                        .flex_1()
                        .h_full()
                        .items_center()
                        .justify_center()
                        .gap_3()
                        .child(div().text_color(theme.muted_foreground).child("The tree is empty."))
                        .child(
                            h_flex()
                                .gap_2()
                                .child(Button::new("empty-collections").primary().label("Add Project Collections From Disk…").on_click(cx.listener(|this, _, _, cx| this.choose_top_folders(cx))))
                                .child(Button::new("empty-folders").label(format!("Add Folders of {}…", Path::new(&self.view.root_path).file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_else(|| self.view.root_path.clone()))).on_click(cx.listener(|this, _, _, _| this.run(|model| model.set_sheet(Some(ActiveSheet::Adopt))))))
                                .child(Button::new("empty-new").label("New Node…").on_click(cx.listener(|this, _, _, _| this.run(|model| model.set_sheet(Some(ActiveSheet::NewNode { parent: None })))))),
                        )
                        .into_any_element(),
                    None => div().flex_1().h_full().flex().items_center().justify_center().text_color(theme.muted_foreground).child("Select a node: projects, topics and folders are in the Project Explorer, on the left.").into_any_element(),
                    Some(detail) if matches!(self.view.tab, DetailTab::Story | DetailTab::Workstreams) && self.shown.is_none() => {
                        self.host(window, cx);
                        v_flex().flex_1().min_w_0().h_full().child(self.header(&detail, cx)).child(self.tabs(cx)).child(self.page_bar(cx)).child(div().flex_1().min_h_0().child(self.hosted_page(asking, cx))).into_any_element()
                    }
                    Some(detail) => {
                        let viewer = self.viewer(window, cx);
                        let viewer = match viewer {
                            Some(viewer) => Some(viewer),
                            None => self.pane_empty(cx),
                        };
                        v_flex()
                            .flex_1()
                            .min_w_0()
                            .h_full()
                            .child(self.header(&detail, cx))
                            .child(self.tabs(cx))
                            .child(match viewer {
                                None => h_flex().flex_1().min_h_0().items_start().child(div().id("list").h_full().overflow_y_scroll().track_scroll(&self.lists.scroll).flex_1().child(self.list(cx))).into_any_element(),
                                Some(viewer) => {
                                    // The list and what is shown beside it, the divider dragged; where it was left is kept
                                    // for each tab, and the list can be closed (`SplitPanes`).
                                    let split = self.split();
                                    let store = cx.global::<crate::keys::Keys>().store();
                                    let (width, closed) = (split.width(&store), split.shows_closed(&store));
                                    let list = div().id("list").size_full().overflow_y_scroll().track_scroll(&self.lists.scroll).child(self.list(cx));
                                    let kept = split.clone();
                                    div()
                                        .flex_1()
                                        .min_h_0()
                                        .size_full()
                                        .child(
                                            // Named apart while the list is closed: opened again, the split starts over from the kept width.
                                            h_resizable(SharedString::from(format!("split-{}{}", self.view.tab.id(), if closed { "-closed" } else { "" })))
                                                .child(resizable_panel().size(px(width as f32)).size_range(px(split.min_left as f32)..px(1200.)).visible(!closed).child(list))
                                                .child(resizable_panel().size_range(px(split.min_right as f32)..px(4000.)).child(self.beside_list(viewer, split.collapsible, closed, cx)))
                                                .on_resize(move |state, _, cx| {
                                                    if let Some(width) = state.read(cx).sizes().first() {
                                                        let _ = kept.save_width(&cx.global::<crate::keys::Keys>().store(), f64::from(f32::from(*width)));
                                                    }
                                                }),
                                        )
                                        .into_any_element()
                                }
                            })
                            .into_any_element()
                    }
                };
                let panel = (self.view.assistant_placement == AssistantPlacement::Panel).then(|| self.assistant_pane(window, cx));
                h_flex()
                    .size_full()
                    .items_start()
                    .when(!away, |row| {
                        // Its right edge is dragged: 240 … 460 wide, kept in the preferences (the Swift app's sidebar).
                        // With a node shown, the button that puts it away sits on its line (as a list's does).
                        let fold = self.view.selection.is_some().then(|| {
                            fold_button("explorer-toggle", "Hide the Project Explorer", false, cx.listener(|this, _, _, cx| this.toggle_explorer(cx)), cx)
                        });
                        row.child(self.explorer(cx)).child(
                            div()
                                .id("explorer-edge")
                                .test_support()
                                .aria_label("The edge of the Project Explorer")
                                .relative()
                                .w(px(4.))
                                .h_full()
                                .flex_none()
                                .cursor_col_resize()
                                .on_drag(ExplorerEdge, |edge, _, _, cx| cx.new(|_| edge.clone()))
                                .when_some(fold, |edge, fold| edge.child(deferred(div().absolute().top(px(4.)).left(px(-8.)).child(fold)).with_priority(1))),
                        )
                    })
                    .when(away, |row| {
                        // Put away: a narrow strip, left of the line, with the button that brings it back.
                        row.child(
                            v_flex()
                                .w(px(22.))
                                .h_full()
                                .flex_none()
                                .items_center()
                                .pt(px(4.))
                                .border_r_1()
                                .border_color(theme.border)
                                .bg(theme.sidebar)
                                .child(fold_button("explorer-toggle", "Show the Project Explorer", true, cx.listener(|this, _, _, cx| this.toggle_explorer(cx)), cx)),
                        )
                    })
                    .on_drag_move(cx.listener(|this, event: &DragMoveEvent<ExplorerEdge>, _, cx| {
                        let width = f32::from(event.event.position.x - event.bounds.left()).clamp(240., 460.);
                        if (width - this.explorer_width).abs() >= 2. {
                            this.explorer_width = width;
                            let _ = cx.global::<crate::keys::Keys>().store().put(EXPLORER_WIDTH_KEY, StoredValue::Number(f64::from(width)));
                            cx.notify();
                        }
                    }))
                    .child(detail)
                    .when_some(panel, |row, pane| row.child(div().id("assistant-panel").test_support().aria_label("The assistant's panel").w(px(380.)).flex_none().h_full().border_l_1().border_color(theme.border).child(pane)))
                    .into_any_element()
            }
        };
        v_flex()
            .id("shell")
            .key_context("Shell")
            // A question takes Return and Escape whatever has the focus.
            .when(asking && !filling, |shell| shell.on_action(cx.listener(|this, _: &Confirm, _, _| this.answer(true))).on_action(cx.listener(|this, _: &Cancel, _, _| this.answer(false))))
            .when(filling, |shell| {
                // Return and Escape are first the prompts editor's, when the sheet holds one with something open.
                shell
                    .on_action(cx.listener(|this, _: &Confirm, window, cx| {
                        let editor = this.form.as_ref().and_then(|form| form.prompts.clone());
                        if !editor.is_some_and(|editor| editor.update(cx, |editor, cx| editor.took_return(window, cx))) {
                            this.submit_form(cx);
                        }
                    }))
                    .on_action(cx.listener(|this, _: &Cancel, window, cx| {
                        let editor = this.form.as_ref().and_then(|form| form.prompts.clone());
                        if !editor.is_some_and(|editor| editor.update(cx, |editor, cx| editor.took_escape(window, cx))) {
                            this.cancel_form();
                        }
                    }))
            })
            .when(!asking && !filling, |shell| {
                shell
                    .on_action(cx.listener(|this, _: &Confirm, window, cx| this.pane_key(true, window, cx)))
                    .on_action(cx.listener(|this, _: &Cancel, window, cx| this.pane_key(false, window, cx)))
            })
            .on_action(cx.listener(|this, action: &crate::markdown::OpenLink, _, cx| {
                // The view gives only web and mail addresses; anything else that reaches here is nothing.
                if !crate::markdown::followed(&action.url) {
                    return;
                }
                let what = this.model.open_link(Some(&action.url));
                this.open(what, cx);
            }))
            .on_action(cx.listener(|this, action: &crate::assistant::AssistantDo, window, cx| {
                if let Some(pane) = this.assistant.clone() {
                    let what = action.what.clone();
                    pane.update(cx, |pane, cx| pane.act(&what, window, cx));
                }
            }))
            .on_action(cx.listener(|this, action: &crate::keys::Operate, window, cx| this.operate(action, window, cx)))
            .on_action(cx.listener(|this, action: &NodeDo, _, cx| this.node_do(action, cx)))
            .on_action(cx.listener(|this, action: &RowDo, _, cx| this.row_do(action, cx)))
            .on_action(cx.listener(|this, _: &ListUp, window, cx| if this.in_lists(window, cx) { this.list_step(-1, cx) }))
            .on_action(cx.listener(|this, _: &ListDown, window, cx| if this.in_lists(window, cx) { this.list_step(1, cx) }))
            .on_action(cx.listener(|this, _: &ListLeft, window, cx| if !this.story_arrow("left", window, cx) && this.in_lists(window, cx) { this.list_fold(true, cx) }))
            .on_action(cx.listener(|this, _: &ListRight, window, cx| if !this.story_arrow("right", window, cx) && this.in_lists(window, cx) { this.list_fold(false, cx) }))
            .on_action(cx.listener(|this, _: &ListOpen, window, cx| if this.in_lists(window, cx) { this.list_key("rename", cx) }))
            .on_action(cx.listener(|this, _: &ListDelete, window, cx| if this.in_lists(window, cx) { this.list_key("trash", cx) }))
            .on_action(cx.listener(|this, _: &ListCopy, window, cx| if this.in_lists(window, cx) { this.list_key("copy-path", cx) }))
            .on_action(cx.listener(|this, _: &ListPaste, window, cx| if this.in_lists(window, cx) { this.paste_here(None, cx) }))
            .on_action(cx.listener(|this, _: &NewNode, _, _| {
                let parent = this.model.selected_item();
                this.run(move |model| model.set_sheet(Some(ActiveSheet::NewNode { parent })));
            }))
            .on_action(cx.listener(|this, _: &Refresh, _, _| this.run(|model| model.refresh())))
            .on_action(cx.listener(|this, _: &UpdateTree, _, _| this.run(|model| model.update_from_disk(None))))
            .on_action(cx.listener(|this, _: &ToggleHidden, _, _| {
                let shown = this.model.show_hidden();
                this.run(move |model| model.set_show_hidden(!shown));
            }))
            .size_full()
            .relative()
            .bg(theme.background)
            .text_color(theme.foreground)
            .when_some(self.view.error_message.clone(), |shell, message| {
                shell.child(h_flex().id("error").test_support().aria_label(message.clone()).px_3().py_1().gap_2().bg(theme.danger.opacity(0.15)).child(div().flex_1().min_w_0().child(message)).child(Button::new("dismiss-error").ghost().small().label("Dismiss").on_click(cx.listener(|this, _, _, _| this.run(|model| model.dismiss_error())))))
            })
            .child(div().flex_1().min_h_0().child(content))
            .when(self.view.working > 0, |shell| shell.child(h_flex().absolute().bottom_1().right_2().gap_1().text_xs().text_color(theme.muted_foreground).child(Spinner::new().xsmall()).child("Working…")))
            .children(self.form(cx))
            .children(self.confirmation(cx))
    }
}

impl Drop for Shell {
    fn drop(&mut self) {
        self.desk.closed(&self.model.id);
        self.worker.stop();
        let _ = &self.dirty;
    }
}

/// The keys of the application that do not belong to one field.
pub fn bind_keys(cx: &mut App) {
    cx.bind_keys([
        KeyBinding::new("enter", crate::addemail::AddChosen, Some("AddEmails")),
        KeyBinding::new("enter", crate::assistant::AssistantYes, Some("AssistantWindow")),
        KeyBinding::new("escape", crate::assistant::AssistantNo, Some("AssistantWindow")),
        KeyBinding::new("escape", crate::addemail::CloseAdd, Some("AddEmails")),
        KeyBinding::new("up", ListUp, Some("Shell")),
        KeyBinding::new("down", ListDown, Some("Shell")),
        KeyBinding::new("left", ListLeft, Some("Shell")),
        KeyBinding::new("right", ListRight, Some("Shell")),
        KeyBinding::new("enter", ListOpen, Some("Shell")),
        KeyBinding::new("backspace", ListDelete, Some("Shell")),
        KeyBinding::new("delete", ListDelete, Some("Shell")),
        KeyBinding::new("cmd-c", ListCopy, Some("Shell")),
        KeyBinding::new("cmd-v", ListPaste, Some("Shell")),
        KeyBinding::new("enter", Confirm, Some("Shell")),
        KeyBinding::new("escape", Cancel, Some("Shell")),
        KeyBinding::new("up", RowUp, Some("Explorer")),
        KeyBinding::new("down", RowDown, Some("Explorer")),
        KeyBinding::new("left", RowLeft, Some("Explorer")),
        KeyBinding::new("right", RowRight, Some("Explorer")),
        KeyBinding::new("cmd-q", Quit, None),
        KeyBinding::new("enter", RenameSelected, Some("Explorer")),
        // The operations' own keys are the hot keys' (`keys::init`): the user can change them.
    ]);
}

/// Opens a main window on the desk's window `id`.
pub fn open_main(desk: Arc<Desk>, id: String, home: String, cx: &mut App) {
    // Where the main window was left; a second one opens beside the one in front, not on top of it.
    let store = cx.global::<crate::keys::Keys>().store.clone();
    let sibling = crate::owned::a_main(cx).and_then(|front| front.update(cx, |_, window, _| window.bounds()).ok());
    let bounds = crate::owned::opening(crate::owned::MAIN, &store, sibling, size(px(1180.), px(760.)), cx);
    let options = WindowOptions { window_bounds: Some(WindowBounds::Windowed(bounds)), window_min_size: Some(size(px(900.), px(560.))), titlebar: Some(TitlebarOptions { title: Some("WorkTrail".into()), ..Default::default() }), ..Default::default() };
    gpui_kit::open_window(options, cx, move |window, cx| cx.new(|cx| Shell::new(desk, &id, home, window, cx))).detach_and_log_err(cx);
}
