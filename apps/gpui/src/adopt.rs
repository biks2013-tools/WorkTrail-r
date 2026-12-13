//! The sheet "Which folders are in the tree": the folders under the tree's folder (or under one node), ticked to
//! become nodes or unticked to leave the tree. In place of upstream's app/Sources/worktree-app/AdoptSheet.swift.
//! What is decided is `worktrail_view::folders::ScanModel`; this draws it and reads the folders (`scan`) away from
//! the window's thread. Nothing is moved or deleted: the sheet's button runs `adopt`, `node release`, `top remove`.

use gpui_kit::component::button::*;
use gpui_kit::component::menu::ContextMenuExt as _;
use gpui_kit::component::{ActiveTheme as _, Selectable as _, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use std::collections::BTreeSet;
use std::sync::Arc;
use worktrail_view::folders::ScanModel;
use worktrail_view::models::{NodeKind, ScannedFolder};
use worktrail_view::sheets::AdoptScope;
use worktrail_view::workspace::Workspace;

/// Something asked of a folder's row from its menu: the folder by its path, and what ("folder", "project", "topic":
/// mark its subfolders as that; "clear": take their marks away).
#[derive(Clone, PartialEq, Debug, Action)]
#[action(namespace = worktrail, no_json)]
pub struct FolderDo {
    pub path: SharedString,
    pub what: SharedString,
}

pub struct FoldersSheet {
    model: Arc<Workspace>,
    /// The node whose folders are listed, or none for the whole tree.
    scope: Option<AdoptScope>,
    scan: ScanModel,
    /// The folder the list is of.
    place: String,
    /// The folders whose subfolders are being read.
    loading: BTreeSet<String>,
    /// A marking of a folder's subfolders that waits for them to be read.
    waiting: Option<(String, Option<NodeKind>)>,
    focus: FocusHandle,
}

impl FoldersSheet {
    pub fn new(model: Arc<Workspace>, scope: Option<AdoptScope>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let place = scope.as_ref().map_or_else(|| model.view().root_path, |scope| scope.dir.clone());
        let mut sheet = FoldersSheet { place, model, scope, scan: ScanModel::default(), loading: BTreeSet::new(), waiting: None, focus: cx.focus_handle() };
        sheet.read(None, window, cx);
        sheet
    }

    /// Where the keys rest while the sheet is shown, so that Return and Escape reach the window.
    pub fn keys(&self) -> FocusHandle {
        self.focus.clone()
    }

    /// What is decided, for the window that does it and for the tests.
    pub fn scan(&self) -> &ScanModel {
        &self.scan
    }

    /// Reads the first levels (no path), or the subfolders of a folder that was opened.
    fn read(&mut self, path: Option<String>, window: &mut Window, cx: &mut Context<Self>) {
        let dir = match &path {
            Some(path) => {
                let Some(entry) = self.scan.find(path) else { return };
                if !self.loading.insert(path.clone()) {
                    return;
                }
                Some(entry.dir.clone())
            }
            None => self.scope.as_ref().map(|scope| scope.dir.clone()),
        };
        let model = self.model.clone();
        let done = cx.background_spawn(async move { model.scan(dir.as_deref(), ScanModel::DEPTH).map(|answer| answer.children).map_err(|error| error.message) });
        cx.spawn_in(window, async move |this, cx| {
            let answer: Result<Vec<ScannedFolder>, String> = done.await;
            let _ = this.update(cx, |this, cx| {
                match (&path, answer) {
                    (None, answer) => {
                        let prefix = this.scope.as_ref().map(|scope| scope.path.clone()).unwrap_or_default();
                        this.scan.load(answer.as_deref().map_err(|problem| problem.clone()), &prefix);
                    }
                    (Some(path), Ok(children)) => {
                        this.scan.graft(path, &children);
                        this.loading.remove(path);
                        if let Some((_, kind)) = this.waiting.take_if(|(waiting, _)| waiting == path) {
                            this.scan.mark(Some(path), kind);
                        }
                    }
                    (Some(path), Err(problem)) => {
                        this.scan.problem = Some(problem);
                        this.loading.remove(path);
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Reads everything again and forgets what was ticked: after the tool refused a part of it, the list on
    /// screen is no longer what is on disk.
    pub fn read_again(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.scan.clear();
        self.waiting = None;
        self.read(None, window, cx);
    }

    /// Marks the subfolders of a folder, or clears their marks; they are read first when they were not yet.
    fn mark_inside(&mut self, asked: &FolderDo, window: &mut Window, cx: &mut Context<Self>) {
        let kind = NodeKind::ALL.into_iter().find(|kind| kind.id() == asked.what.as_ref());
        if kind.is_none() && asked.what.as_ref() != "clear" {
            return;
        }
        let path = asked.path.to_string();
        let Some(entry) = self.scan.find(&path) else { return };
        if entry.more {
            self.scan.expanded.insert(path.clone());
            self.waiting = Some((path.clone(), kind));
            self.read(Some(path), window, cx);
        } else {
            self.scan.mark(Some(&path), kind);
        }
        cx.notify();
    }

    fn open(&mut self, path: String, window: &mut Window, cx: &mut Context<Self>) {
        if self.scan.toggle(&path) {
            self.read(Some(path), window, cx);
        }
        cx.notify();
    }
}

impl Render for FoldersSheet {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let muted = theme.muted_foreground;
        let mark = |id: &'static str, label: &'static str, kind: Option<NodeKind>, cx: &mut Context<Self>| {
            Button::new(id).ghost().small().label(label).on_click(cx.listener(move |this, _, _, cx| {
                match kind {
                    Some(kind) => this.scan.mark(None, Some(kind)),
                    None => this.scan.clear(),
                }
                cx.notify();
            }))
        };
        let top = if self.scope.is_some() { "Mark all directly inside as:" } else { "Mark all at the top as:" };
        let bar = h_flex()
            .gap_1()
            .child(div().id("folders-place").test_support().aria_label(self.place.clone()).flex_1().min_w_0().truncate().text_xs().text_color(muted).child(self.place.clone()))
            .child(div().text_xs().text_color(muted).child(top))
            .child(mark("folders-all-folder", "Folders", Some(NodeKind::Folder), cx))
            .child(mark("folders-all-project", "Projects", Some(NodeKind::Project), cx))
            .child(mark("folders-all-topic", "Topics", Some(NodeKind::Topic), cx))
            .child(mark("folders-clear", "Clear Everything", None, cx));
        let mut list = v_flex().id("folders-list").flex_1().min_h_0().overflow_y_scroll().border_1().border_color(theme.border).rounded_md();
        let rows = self.scan.rows();
        if !self.scan.loaded {
            list = list.child(div().id("folders-reading").p_2().text_sm().text_color(muted).child("Reading the folders…"));
        } else if rows.is_empty() {
            let said = self.scan.problem.clone().unwrap_or_else(|| "This folder has no subfolders that could be cases. A folder made in the Finder shows here the next time this list is opened.".to_string());
            list = list.child(div().id("folders-none").test_support().aria_label(said.clone()).p_2().text_sm().text_color(muted).child(said));
        }
        for row in rows {
            let entry = row.entry;
            let (on, chosen) = (self.scan.is_on(&entry), self.scan.chosen.get(&entry.path).copied());
            let state = self.scan.state(&entry);
            let opens = entry.more || !entry.children.is_empty();
            let open = self.scan.expanded.contains(&entry.path);
            let counts = match (entry.folders, entry.files) {
                (0, 0) => String::new(),
                (folders, 0) => format!("{folders} folder(s)"),
                (0, files) => format!("{files} file(s)"),
                (folders, files) => format!("{folders} folder(s), {files} file(s)"),
            };
            let label = format!("{} · {}{}", entry.name, if on { "ticked" } else { "not ticked" }, state.as_ref().map(|state| format!(" · {state}")).unwrap_or_default());
            let (toggle, tick) = (entry.path.clone(), entry.path.clone());
            let mut line = h_flex()
                .id(SharedString::from(format!("folder-row-{}", entry.path)))
                .test_support()
                .aria_label(label)
                .gap_2()
                .pl(px(8. + 16. * row.depth as f32))
                .pr_2()
                .py_1()
                .child(
                    div()
                        .id(SharedString::from(format!("folder-open-{}", entry.path)))
                        .test_support()
                        .aria_label("open or close")
                        .w(px(14.))
                        .text_color(muted)
                        .when(opens, |chevron| {
                            chevron.cursor_pointer().child(if self.loading.contains(&entry.path) { "…" } else if open { "▾" } else { "▸" }).on_click(cx.listener(move |this, _, window, cx| this.open(toggle.clone(), window, cx)))
                        }),
                )
                .child(
                    div()
                        .id(SharedString::from(format!("folder-tick-{}", entry.path)))
                        .test_support()
                        .aria_label("tick")
                        .when(entry.unreadable, |tick| tick.text_color(muted))
                        .when(!entry.unreadable, |box_| {
                            box_.cursor_pointer().on_click(cx.listener(move |this, _, _, cx| {
                                this.scan.set(&tick, !on);
                                cx.notify();
                            }))
                        })
                        .child(if on { "☑" } else { "☐" }),
                )
                .child(div().min_w_0().truncate().child(entry.name.clone()))
                .child(div().text_xs().text_color(muted).child(counts))
                .child(div().flex_1());
            if let Some(state) = state {
                line = line.child(div().min_w_0().truncate().text_xs().text_color(muted).child(state));
            }
            if let Some(chosen) = chosen {
                for kind in NodeKind::ALL {
                    let path = entry.path.clone();
                    line = line.child(Button::new(SharedString::from(format!("folder-kind-{}-{}", kind.id(), entry.path))).small().ghost().selected(kind == chosen).label(kind.label()).on_click(cx.listener(move |this, _, _, cx| {
                        this.scan.set_kind(&path, kind);
                        cx.notify();
                    })));
                }
            }
            list = if opens {
                let path = SharedString::from(entry.path.clone());
                list.child(line.context_menu(move |menu, _, _| {
                    let item = |what: &'static str| Box::new(FolderDo { path: path.clone(), what: what.into() });
                    menu.menu("Mark Its Subfolders as Folders", item("folder")).menu("Mark Its Subfolders as Projects", item("project")).menu("Mark Its Subfolders as Topics", item("topic")).separator().menu("Clear Its Subfolders", item("clear"))
                }))
            } else {
                list.child(line)
            };
        }
        let said = self.scan.problem.as_ref().map_or_else(|| self.scan.summary(), |problem| format!("Problem: {problem}"));
        v_flex()
            .id("folders-sheet")
            .track_focus(&self.focus)
            .on_action(cx.listener(|this, asked: &FolderDo, window, cx| this.mark_inside(asked, window, cx)))
            .size_full()
            .gap_2()
            .child(bar)
            .child(list)
            .child(div().id("folders-summary").test_support().aria_label(said.clone()).text_xs().text_color(if self.scan.problem.is_some() { theme.danger } else { muted }).child(said))
    }
}
