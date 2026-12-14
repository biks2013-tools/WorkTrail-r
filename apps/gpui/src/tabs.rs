//! The Files and the Documents tabs of a node: their bars, their rows, what a row's menu asks (of the row, or of all
//! the chosen rows), and beside the list the one item chosen, with a document's line of versions and what changed
//! since the version before.

use crate::forms::Local;
use crate::lists::*;
use crate::shell::{RowDo, Shell, when};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::menu::DropdownMenu as _;
use gpui_kit::component::{ActiveTheme as _, Disableable as _, Selectable as _, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::Arc;
use worktrail_view::format::{self, FormatLocale};
use worktrail_view::memory::ViewMemory;
use worktrail_view::models::*;
use worktrail_view::sheets::{ActiveSheet, DetailTab, TrashRequest};

const LOCALE: FormatLocale = FormatLocale::EnGb;

/// A part of a version to show: its title, its words when they are compared, its text, whether only its start was
/// read, and the pictures of the page now and before.
type Detail = (String, Option<Vec<WordRun>>, String, bool, Option<String>, Option<String>);

fn bar_do(what: impl Into<String>) -> Box<dyn Action> {
    Box::new(RowDo { row: "bar".into(), key: "".into(), what: what.into().into() })
}

fn role_of(word: &str) -> Option<Option<FileRole>> {
    if word == "none" {
        return Some(None);
    }
    FileRole::ALL.into_iter().find(|role| role.id() == word).map(Some)
}

fn memory(cx: &App) -> ViewMemory<Arc<dyn worktrail_view::memory::Store>> {
    ViewMemory::new(cx.global::<crate::keys::Keys>().store.clone())
}

impl Shell {
    // The files of the node.

    /// The files the list shows, top to bottom, each with its place in the model's list.
    pub(crate) fn files_listed(&self) -> Vec<(usize, &CaseFile)> {
        let hidden = self.model.show_hidden();
        let filter = self.lists.files_filter;
        let seen: Vec<(usize, &CaseFile)> = self.view.files.iter().enumerate().filter(|(_, file)| hidden || !file.is_hidden()).collect();
        if self.lists.files_flat {
            return seen.into_iter().filter(|(_, file)| !file.is_folder() && filter.takes(file)).collect();
        }
        // With a filter, a folder is listed for what it holds.
        let holds: HashSet<String> = if filter == FilesFilter::Everything {
            HashSet::new()
        } else {
            seen.iter()
                .filter(|(_, file)| !file.is_folder() && filter.takes(file))
                .flat_map(|(_, file)| {
                    let parts: Vec<&str> = file.path.split('/').collect();
                    (1..parts.len()).map(|depth| parts[..depth].join("/")).collect::<Vec<_>>()
                })
                .collect()
        };
        let closed = &self.lists.files_closed;
        seen.into_iter()
            .filter(|(_, file)| if file.is_folder() { filter == FilesFilter::Everything || holds.contains(&file.path) } else { filter.takes(file) })
            .filter(|(_, file)| !closed.iter().any(|above| file.path.starts_with(&format!("{above}/"))))
            .collect()
    }

    fn chosen_files(&self) -> Vec<CaseFile> {
        self.view.files.iter().filter(|file| self.lists.chosen.contains(&file.file)).cloned().collect()
    }

    /// The files something asked of a row is done to.
    fn file_targets(&self, key: &str) -> Vec<CaseFile> {
        let keys = self.targets(key);
        self.view.files.iter().filter(|file| keys.contains(&file.file)).cloned().collect()
    }

    pub(crate) fn files_tab(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let node_folder = self.view.detail.as_ref().map(|detail| detail.folder.clone());
        let hidden = self.view.files.iter().filter(|file| file.is_hidden()).count();
        let (flat, filter, showing) = (self.lists.files_flat, self.lists.files_filter, self.model.show_hidden());
        let folders = self.view.files.iter().any(|file| file.is_folder());
        let chosen = self.lists.chosen.len();
        let bar = h_flex()
            .id("files-bar")
            .px_3()
            .py_1()
            .gap_1()
            .flex_wrap()
            .border_b_1()
            .border_color(theme.border)
            .child(Button::new("files-tree").ghost().small().label("Tree").selected(!flat).on_click(cx.listener(|this, _, _, cx| this.bar(&"files-tree".into(), cx))))
            .child(Button::new("files-flat").ghost().small().label("List").selected(flat).on_click(cx.listener(|this, _, _, cx| this.bar(&"files-flat".into(), cx))))
            .child(Button::new("files-filter").ghost().small().label(format!("Show: {}", filter.label())).dropdown_menu(move |menu, _, _| {
                let mut menu = [FilesFilter::Everything, FilesFilter::NotMarked].into_iter().chain(FileRole::ALL.into_iter().map(FilesFilter::Role)).fold(menu, |menu, one| menu.menu_with_check(one.label(), one == filter, bar_do(format!("filter-{}", one.id()))));
                menu = menu.separator();
                menu.menu_with_check(format!("Show Hidden ({hidden})"), showing, bar_do("show-hidden"))
            }))
            .when(chosen > 0, |bar| {
                bar.child(div().id("files-selected").test_support().aria_label(format!("{chosen} selected")).px_1().text_xs().text_color(theme.muted_foreground).child(format!("{chosen} selected"))).child(
                    Button::new("files-mark").ghost().small().label("Mark As").dropdown_menu(|menu, _, _| FileRole::ALL.into_iter().fold(menu, |menu, role| menu.menu(role.label(), bar_do(format!("mark-{}", role.id())))).separator().menu("Not Marked", bar_do("mark-none"))),
                )
            })
            .child(Button::new("files-new-folder").icon(gpui_kit::assets::IconName::FolderPlus).ghost().small().label("New Folder…").on_click(cx.listener(|this, _, _, cx| this.bar(&"files-new-folder".into(), cx))))
            .when(!flat && folders, |bar| {
                bar.child(Button::new("files-expand").icon(gpui_kit::assets::IconName::ChevronsUpDown).ghost().small().label("Expand All").on_click(cx.listener(|this, _, _, cx| this.bar(&"expand".into(), cx))))
                    .child(Button::new("files-collapse").icon(gpui_kit::assets::IconName::ChevronsDownUp).ghost().small().label("Collapse All").on_click(cx.listener(|this, _, _, cx| this.bar(&"collapse".into(), cx))))
            })
            .child(Button::new("files-paste").icon(gpui_kit::assets::IconName::ClipboardPaste).ghost().small().label("Paste").on_click(cx.listener(|this, _, _, cx| this.paste_here(None, cx))))
            .child(Button::new("files-refresh").icon(gpui_kit::assets::IconName::RefreshCw).ghost().small().label("Refresh").on_click(cx.listener(|this, _, _, _| this.run(|model| model.refresh()))))
            .child(Button::new("files-folder").icon(gpui_kit::assets::IconName::FolderOpen).ghost().small().label("Folder").on_click(cx.listener(move |this, _, _, cx| {
                let what = this.model.show_in_finder(node_folder.as_deref());
                this.open(what, cx);
            })));
        let note = |id: &'static str, text: &str| div().id(id).test_support().aria_label(text.to_string()).p_4().text_color(theme.muted_foreground).child(text.to_string());
        if self.view.files.is_empty() {
            *self.lists.listed.borrow_mut() = Arc::new(Vec::new());
            return v_flex().child(bar).child(note("files-none", "No files")).into_any_element();
        }
        let listed = self.files_listed();
        *self.lists.listed.borrow_mut() = Arc::new(listed.iter().map(|(_, file)| file.file.clone()).collect());
        if listed.is_empty() && hidden == self.view.files.len() && !showing {
            return v_flex()
                .child(bar)
                .child(note("files-all-hidden", "Everything here is hidden"))
                .child(h_flex().px_4().child(Button::new("files-show-hidden").small().label("Show Hidden").on_click(cx.listener(|this, _, _, cx| this.bar(&"show-hidden".into(), cx)))))
                .into_any_element();
        }
        if listed.is_empty() {
            return v_flex().child(bar).child(note("files-no-match", "No file here is of this kind.")).into_any_element();
        }
        // The folders files can be moved to: every one of the node.
        let all_folders: Vec<String> = self.view.files.iter().filter(|file| file.is_folder()).map(|file| file.path.clone()).collect();
        let rows: Vec<AnyElement> = listed
            .into_iter()
            .map(|(ix, file)| {
                let folder = file.is_folder();
                let many = self.many(&file.file);
                let n = |one: &str, several: &str| if many > 1 { several.replace("{n}", &many.to_string()) } else { one.to_string() };
                let closed = folder && self.lists.files_closed.contains(&file.path);
                let role = match (file.marked, file.role) {
                    (Some(own), _) => format!("{} · ", own.label()),
                    (None, Some(above)) => format!("({}) · ", above.label()),
                    _ => String::new(),
                };
                let inside = if closed {
                    let marked = self.view.files.iter().filter(|one| one.marked.is_some() && one.path.starts_with(&format!("{}/", file.path))).count();
                    if marked > 0 { format!("{marked} marked inside · ") } else { String::new() }
                } else {
                    String::new()
                };
                let facts = if folder { format!("{inside}{role}folder") } else { format!("{role}{}{} · {}", if flat && !file.parent().is_empty() { format!("{} · ", file.parent()) } else { String::new() }, format::size(file.size, LOCALE), when(Some(&file.modified))) };
                let mut items: Vec<(String, String)> = Vec::new();
                if folder {
                    items.push((format!("Paste into “{}”", file.name), "paste".into()));
                    items.push((String::new(), String::new()));
                }
                for role in FileRole::ALL {
                    items.push((format!("Mark As\t{}", role.label()), format!("mark-{}", role.id())));
                }
                items.push(("Mark As\tNot Marked".into(), "mark-none".into()));
                items.push((String::new(), String::new()));
                if file.hidden_here == Some(true) {
                    items.push(("Show Again".into(), "show".into()));
                } else if file.is_hidden() {
                    items.push(("Hidden with the folder it is in".into(), "nothing".into()));
                } else {
                    items.push(("Hide".into(), "hide".into()));
                }
                items.push((String::new(), String::new()));
                items.extend(menu(&[("Open", "open"), ("Show in Finder", "finder")]));
                if folder {
                    items.push(("Open in cmux".into(), "cmux".into()));
                }
                items.push((n("Copy Path", "Copy {n} Paths"), "copy-path".into()));
                items.push((n("Copy Path in the Node", "Copy {n} Paths in the Node"), "copy-node-path".into()));
                items.push((if file.note.is_some() { "Edit Note…" } else { "Add Note…" }.into(), "note".into()));
                items.push((String::new(), String::new()));
                items.push(("Rename…".into(), "rename".into()));
                items.push((if folder { format!("New Folder in “{}”…", file.name) } else { "New Folder Here…".to_string() }, "mkdir".into()));
                let moved = self.targets(&file.file);
                let moved_paths: Vec<&str> = self.view.files.iter().filter(|one| moved.contains(&one.file)).map(|one| one.path.as_str()).collect();
                items.push((format!("{}\tThe Top of the Node", n("Move To", "Move {n} To")), "move:".into()));
                for target in all_folders.iter().filter(|target| !moved_paths.iter().any(|path| *target == path || target.starts_with(&format!("{path}/")))) {
                    items.push((format!("{}\t“{target}”", n("Move To", "Move {n} To")), format!("move:{target}")));
                }
                items.push((String::new(), String::new()));
                items.push((n("Move to Trash…", "Move {n} to Trash…"), "trash".into()));
                let mut row = Row::new("file", ix, file.file.clone(), file.name.clone());
                row.label = file.name.clone();
                row.facts = format!("{}{facts}", if file.note.is_some() { "✎ · " } else { "" });
                row.depth = if flat { 0 } else { file.depth.max(0) as usize };
                row.dim = file.is_hidden();
                row.lead = if folder { Some(if closed { "▸" } else { "▾" }) } else if flat { None } else { Some("") };
                row.toggle = folder;
                row.takes = folder;
                row.menu = items;
                self.row(row, cx)
            })
            .collect();
        v_flex().child(bar).children(rows).into_any_element()
    }

    /// What a row of the files was asked. False: not one of these, the window's older answers take it.
    pub(crate) fn files_do(&mut self, key: &str, what: &str, cx: &mut Context<Self>) -> bool {
        let Some(file) = self.view.files.iter().find(|file| file.file == key).cloned() else { return true };
        let targets = self.file_targets(key);
        match what {
            "toggle" if file.is_folder() => {
                if !self.lists.files_closed.remove(&file.path) {
                    self.lists.files_closed.insert(file.path.clone());
                }
                self.remember_set(FILES_CLOSED, &self.lists.files_closed, cx);
                cx.notify();
            }
            "trash" => {
                self.asking = Some(crate::shell::Question::Files(targets));
                cx.notify();
            }
            "hide" | "show" => {
                let hide = what == "hide";
                self.run(move |model| {
                    model.hide_files(&targets, hide);
                });
            }
            "copy-path" => cx.write_to_clipboard(ClipboardItem::new_string(targets.iter().map(|file| file.file.clone()).collect::<Vec<_>>().join("\n"))),
            "copy-node-path" => cx.write_to_clipboard(ClipboardItem::new_string(targets.iter().map(|file| file.path.clone()).collect::<Vec<_>>().join("\n"))),
            "paste" => self.paste_here(Some(file.path.clone()), cx),
            "cmux" => {
                let folder = file.file.clone();
                self.later(move |model| {
                    let what = model.open_in_cmux(Some(&folder));
                    Box::new(move |this, cx| this.open(what, cx))
                });
            }
            "mkdir" if !file.is_folder() => {
                self.local = Some(Local::NewFolder { inside: file.parent() });
                cx.notify();
            }
            "nothing" => {}
            _ => {
                if let Some(role) = what.strip_prefix("mark-").and_then(role_of) {
                    self.run(move |model| {
                        model.mark(&targets, role);
                    });
                } else if let Some(folder) = what.strip_prefix("move:") {
                    let (paths, folder): (Vec<String>, String) = (targets.iter().map(|file| file.path.clone()).collect(), folder.to_string());
                    self.run(move |model| {
                        model.move_files(&paths, &folder);
                    });
                } else {
                    return false;
                }
            }
        }
        true
    }

    /// What a tab's bar, or a menu of it, was asked.
    pub(crate) fn bar(&mut self, what: &SharedString, cx: &mut Context<Self>) {
        let what = what.as_ref();
        if self.mail_bar(what, cx) {
            cx.notify();
            return;
        }
        match what {
            "files-tree" | "files-flat" => self.lists.files_flat = what == "files-flat",
            "show-hidden" => {
                let shown = self.model.show_hidden();
                self.run(move |model| model.set_show_hidden(!shown));
            }
            "files-new-folder" => {
                let inside = match self.chosen_files().as_slice() {
                    [one] if one.is_folder() => one.path.clone(),
                    [one] => one.parent(),
                    _ => String::new(),
                };
                self.local = Some(Local::NewFolder { inside });
            }
            "expand" => {
                self.lists.files_closed.clear();
                self.remember_set(FILES_CLOSED, &self.lists.files_closed, cx);
            }
            "collapse" => {
                self.lists.files_closed = self.view.files.iter().filter(|file| file.is_folder()).map(|file| file.path.clone()).collect();
                self.remember_set(FILES_CLOSED, &self.lists.files_closed, cx);
            }
            "sort-name" | "sort-date" => {
                let column = if what == "sort-name" { DocumentColumn::Name } else { DocumentColumn::Date };
                // The same item again turns the order round; a date starts with the newest.
                let sort = match self.lists.documents_sort {
                    Some(now) if now.column == column => DocumentSort::new(column, !now.ascending),
                    None if column == DocumentColumn::Name => DocumentSort::new(column, false),
                    _ => DocumentSort::new(column, column == DocumentColumn::Name),
                };
                self.lists.documents_sort = Some(sort);
                let _ = memory(cx).save_text(Some(&sort.text()), DOCUMENTS_SORT);
            }
            "documents-history" => {
                self.lists.documents_history = !self.lists.documents_history;
                let _ = memory(cx).save_flag(self.lists.documents_history, DOCUMENTS_HISTORY);
            }
            "documents-paste" => self.paste_here(None, cx),
            "documents-mail" => {
                let chosen = self.lists.chosen.clone();
                self.run(move |model| model.set_sheet(Some(ActiveSheet::MailDocuments { chosen })));
            }
            "documents-trash" => {
                let documents = self.chosen_documents();
                if !documents.is_empty() {
                    self.run(move |model| model.ask_trash(TrashRequest::Documents(documents)));
                }
            }
            "changes" => {
                self.lists.changes_on = !self.lists.changes_on;
                self.lists.changes = None;
                let _ = memory(cx).save_flag(self.lists.changes_on, CHANGES_ON);
            }
            "changes-text" | "changes-pages" => {
                self.lists.changes_pages = what == "changes-pages";
                let _ = memory(cx).save_flag(self.lists.changes_pages, CHANGES_PAGES);
                self.load_part(cx);
            }
            "changes-taller" | "changes-shorter" => {
                self.lists.changes_height = (self.lists.changes_height + if what == "changes-taller" { 60. } else { -60. }).clamp(80., 600.);
                let _ = memory(cx).save_text(Some(&self.lists.changes_height.to_string()), CHANGES_HEIGHT);
            }
            "changes-prev" | "changes-next" => self.changes_step(if what == "changes-next" { 1 } else { -1 }, cx),
            "alone" => {
                if let Some(changes) = &mut self.lists.changes
                    && let Some(Step::Pair { now, .. }) = changes.step
                {
                    changes.step = Some(Step::Part(now));
                    self.load_part(cx);
                }
            }
            _ => {
                if let Some(filter) = what.strip_prefix("filter-") {
                    self.lists.files_filter = match filter {
                        "all" => FilesFilter::Everything,
                        "none" => FilesFilter::NotMarked,
                        role => FileRole::ALL.into_iter().find(|one| one.id() == role).map_or(FilesFilter::Everything, FilesFilter::Role),
                    };
                } else if let Some(role) = what.strip_prefix("mark-").and_then(role_of) {
                    let files = self.chosen_files();
                    self.run(move |model| {
                        model.mark(&files, role);
                    });
                } else if let Some(pair) = what.strip_prefix("pair:")
                    && let Some((now, old)) = pair.split_once(':')
                    && let (Ok(now), Ok(old)) = (now.parse(), old.parse())
                    && let Some(changes) = &mut self.lists.changes
                {
                    changes.step = Some(Step::Pair { now, old });
                    self.load_part(cx);
                } else if let Some(kind) = what.strip_prefix("new-")
                    && let Some(detail) = &self.view.detail
                {
                    let node = detail.path.clone();
                    self.local = Some(match kind {
                        "word" => Local::NewDocument { node, kind: "docx" },
                        "excel" => Local::NewDocument { node, kind: "xlsx" },
                        "powerpoint" => Local::NewDocument { node, kind: "pptx" },
                        _ => Local::NewDocumentFolder { node, inside: String::new() },
                    });
                }
            }
        }
        cx.notify();
    }

    // The documents of the node.

    fn chosen_documents(&self) -> Vec<SavedDocument> {
        self.view.documents.iter().filter(|document| self.lists.chosen.contains(&document.file)).cloned().collect()
    }

    fn document_targets(&self, key: &str) -> Vec<SavedDocument> {
        let keys = self.targets(key);
        self.view.documents.iter().filter(|document| keys.contains(&document.file)).cloned().collect()
    }

    /// The one document that is chosen.
    pub(crate) fn document_shown(&self) -> Option<&SavedDocument> {
        match self.lists.chosen.as_slice() {
            [one] if self.view.tab == DetailTab::Documents => self.view.documents.iter().find(|document| &document.file == one),
            _ => None,
        }
    }

    pub(crate) fn documents_tab(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let Some(detail) = &self.view.detail else { return div().into_any_element() };
        let (node_id, node_folder) = (detail.id.clone(), detail.folder.clone());
        let sort = self.lists.documents_sort;
        let bar = h_flex()
            .id("documents-bar")
            .px_3()
            .py_1()
            .gap_1()
            .flex_wrap()
            .border_b_1()
            .border_color(theme.border)
            .child(Button::new("documents-new").ghost().small().label("New").dropdown_menu(|menu, _, _| {
                menu.menu("Word Document…", bar_do("new-word")).menu("Excel Workbook…", bar_do("new-excel")).menu("PowerPoint Presentation…", bar_do("new-powerpoint")).separator().menu("Folder…", bar_do("new-folder")).separator().menu("Paste from Clipboard", bar_do("documents-paste"))
            }))
            .child(Button::new("documents-sort").ghost().small().label(match sort {
                Some(DocumentSort { column: DocumentColumn::Name, ascending: true }) | None => "Sort: Name",
                Some(DocumentSort { column: DocumentColumn::Name, ascending: false }) => "Sort: Name, Z to A",
                Some(DocumentSort { column: DocumentColumn::Date, ascending: false }) => "Sort: Newest First",
                Some(DocumentSort { column: DocumentColumn::Date, ascending: true }) => "Sort: Oldest First",
            }).dropdown_menu(move |menu, _, _| {
                let name = matches!(sort, None | Some(DocumentSort { column: DocumentColumn::Name, .. }));
                menu.menu_with_check(if matches!(sort, Some(DocumentSort { column: DocumentColumn::Name, ascending: false })) { "Name (Z to A)" } else { "Name (A to Z)" }, name, bar_do("sort-name"))
                    .menu_with_check(if matches!(sort, Some(DocumentSort { column: DocumentColumn::Date, ascending: true })) { "Date and Time (Oldest First)" } else { "Date and Time (Newest First)" }, !name, bar_do("sort-date"))
            }))
            .child(Button::new("documents-mail").icon(gpui_kit::assets::IconName::Send).ghost().small().label("Send by Email…").on_click(cx.listener(|this, _, _, cx| this.bar(&"documents-mail".into(), cx))))
            .child(Button::new("documents-folder").icon(gpui_kit::assets::IconName::FolderOpen).ghost().small().label("Folder").on_click(cx.listener(move |this, _, _, cx| {
                let what = this.model.show_in_finder(Some(&node_folder));
                this.open(what, cx);
            })));
        if self.view.documents.is_empty() && self.view.document_folders.is_empty() {
            *self.lists.listed.borrow_mut() = Arc::new(Vec::new());
            return v_flex().child(bar).child(div().id("documents-none").test_support().aria_label("No documents").p_4().text_color(theme.muted_foreground).child("No documents")).into_any_element();
        }
        let ordered: Vec<SavedDocument> = match sort {
            Some(sort) => sort.sorted(&self.view.documents),
            None => self.view.documents.clone(),
        };
        let place = |document: &SavedDocument| self.view.documents.iter().position(|one| one.file == document.file).unwrap_or(0);
        let folder_paths: Vec<String> = DocumentFolder::ordered(&self.view.document_folders).into_iter().map(|folder| folder.path).collect();
        let mut listed: Vec<String> = Vec::new();
        let mut rows: Vec<AnyElement> = Vec::new();
        let document_row = |document: &SavedDocument, depth: usize, listed: &mut Vec<String>, cx: &mut Context<Self>| {
            let many = self.many(&document.file);
            let n = |one: &str, several: &str| if many > 1 { several.replace("{n}", &many.to_string()) } else { one.to_string() };
            let origin = if document.is_attachment() { "attachment" } else if document.is_own_file() { "file" } else { "document" };
            let version = document.version.as_ref().map(|version| format!("v{}/{} · ", version.number, version.of)).unwrap_or_default();
            let kind = document.name.rsplit_once('.').map(|(_, ending)| ending.to_uppercase()).unwrap_or_default();
            let elsewhere = if document.node != node_id && document.node != detail.path { format!(" · {}", document.node) } else { String::new() };
            let mut items = menu(&[("Open", "open"), ("Show in Finder", "finder")]);
            if document.is_attachment() {
                items.push(("Show Attachment".into(), "source".into()));
            } else if document.is_own_file() {
                items.push(("Show in Files".into(), "source".into()));
            }
            items.push((if document.note.is_some() { "Edit Note…" } else { "Add Note…" }.into(), "note".into()));
            items.push((String::new(), String::new()));
            if document.is_attachment() {
                items.push(("Not a Document".into(), "unmark".into()));
            } else if !document.is_own_file() {
                items.push(("Rename…".into(), "rename".into()));
            }
            items.push(("Send by Email…".into(), "mail".into()));
            items.push((String::new(), String::new()));
            for path in &folder_paths {
                if document.in_folder() != path {
                    items.push((format!("{}\t“{path}”", n("Move to Folder", "Move {n} Documents to Folder")), format!("folder:{path}")));
                }
            }
            if !document.in_folder().is_empty() || many > 1 {
                items.push((format!("{}\tNo Folder", n("Move to Folder", "Move {n} Documents to Folder")), "folder:".into()));
            }
            items.push((String::new(), String::new()));
            if many > 1 {
                items.push((format!("Link These {many} as Versions, Oldest First"), "link".into()));
                items.push(("Take These Out of Their Versions".into(), "unlink".into()));
            } else {
                let line: Vec<String> = document.line(&self.view.documents).into_iter().map(|one| one.file).collect();
                for other in self.view.documents.iter().filter(|other| other.node == document.node && other.file != document.file && !line.contains(&other.file)) {
                    items.push((format!("Versions\tThis Is the Version After\t“{}”", other.name), format!("after:{}", other.file)));
                    items.push((format!("Versions\tThis Is the Version Before\t“{}”", other.name), format!("before:{}", other.file)));
                }
                if document.version.is_some() {
                    items.push(("Take Out of Its Versions".into(), "unlink".into()));
                }
            }
            items.push((String::new(), String::new()));
            items.push((if document.is_archived() { n("Move Back From History", "Move {n} Documents Back From History") } else { n("Move to History", "Move {n} Documents to History") }, "history".into()));
            items.push((String::new(), String::new()));
            items.push((n("Move to Trash…", "Move {n} Documents to Trash…"), "trash".into()));
            let mut row = Row::new("document", place(document), document.file.clone(), document.name.clone());
            row.facts = format!("{origin} · {version}{}{} · {} · {kind}{elsewhere}", if document.note.is_some() { "✎ · " } else { "" }, when(Some(document.date())), format::size(document.size, LOCALE));
            row.depth = depth;
            row.dim = document.is_archived();
            row.menu = items;
            listed.push(document.file.clone());
            self.row(row, cx)
        };
        let closed: HashSet<String> = self.lists.documents_closed.iter().cloned().collect();
        // Folders first, each with what is in it; then the documents in no folder.
        for folder in DocumentFolder::visible(&self.view.document_folders, &closed) {
            let ix = self.view.document_folders.iter().position(|one| one.path == folder.path).unwrap_or(0);
            let depth = folder.depth().max(0) as usize;
            let open = !closed.contains(&folder.path);
            let inside: Vec<&SavedDocument> = ordered.iter().filter(|document| !document.is_archived() && document.in_folder() == folder.path).collect();
            let mut row = Row::new("folder", ix, folder.path.clone(), folder.name.clone());
            row.label = format!("{} · {} · {}", folder.name, inside.len(), if open { "open" } else { "closed" });
            row.facts = inside.len().to_string();
            row.depth = depth;
            row.lead = Some(if open { "▾" } else { "▸" });
            row.toggle = true;
            row.selectable = false;
            row.takes = true;
            row.menu = menu(&[("New Folder Inside…", "new"), ("Rename…", "rename"), ("", ""), ("Remove Folder…", "remove")]);
            rows.push(self.row(row, cx));
            if open {
                for document in inside {
                    rows.push(document_row(document, depth + 1, &mut listed, cx));
                }
            }
        }
        for document in ordered.iter().filter(|document| !document.is_archived() && !folder_paths.iter().any(|path| path == document.in_folder())) {
            rows.push(document_row(document, 0, &mut listed, cx));
        }
        let history: Vec<&SavedDocument> = ordered.iter().filter(|document| document.is_archived()).collect();
        if !history.is_empty() {
            let open = self.lists.documents_history;
            rows.push(
                h_flex()
                    .id("documents-history")
                    .test_support()
                    .aria_label(format!("History ({})", history.len()))
                    .px_3()
                    .h(px(28.))
                    .border_b_1()
                    .border_color(theme.border)
                    .text_color(theme.muted_foreground)
                    .child(format!("{} History ({})", if open { "▾" } else { "▸" }, history.len()))
                    .on_click(cx.listener(|this, _, _, cx| this.bar(&"documents-history".into(), cx)))
                    .into_any_element(),
            );
            if open {
                for document in history {
                    rows.push(document_row(document, 1, &mut listed, cx));
                }
            }
        }
        *self.lists.listed.borrow_mut() = Arc::new(listed);
        v_flex().child(bar).children(rows).into_any_element()
    }

    /// What a row of the documents, or a folder of them, was asked. False: the window's older answers take it.
    pub(crate) fn documents_do(&mut self, list: &str, key: &str, what: &str, cx: &mut Context<Self>) -> bool {
        if list == "folder" {
            if what == "toggle" {
                if !self.lists.documents_closed.remove(key) {
                    self.lists.documents_closed.insert(key.to_string());
                }
                self.remember_set(DOCUMENTS_CLOSED, &self.lists.documents_closed, cx);
                cx.notify();
                return true;
            }
            return false;
        }
        let Some(document) = self.view.documents.iter().find(|document| document.file == key).cloned() else { return true };
        let targets = self.document_targets(key);
        match what {
            "mail" => {
                let chosen = targets.iter().map(|document| document.file.clone()).collect();
                self.run(move |model| model.set_sheet(Some(ActiveSheet::MailDocuments { chosen })));
            }
            "history" => {
                let archive = !document.is_archived();
                self.run(move |model| {
                    model.archive_documents(&targets, archive);
                });
            }
            "trash" => self.run(move |model| model.ask_trash(TrashRequest::Documents(targets))),
            "source" => self.run(move |model| model.show_source(&document)),
            "link" => {
                // Oldest first, by the date each has.
                let mut line = targets;
                line.sort_by_key(|document| format::internet_date_time(document.date()));
                self.run(move |model| {
                    model.link_versions(&line);
                });
            }
            "unlink" => self.run(move |model| {
                model.unlink_versions(&targets);
            }),
            _ => {
                if let Some(folder) = what.strip_prefix("folder:") {
                    let folder = (!folder.is_empty()).then(|| folder.to_string());
                    self.run(move |model| {
                        model.move_documents(&targets, folder.as_deref());
                    });
                } else if let Some((first, other)) = what.split_once(':').filter(|(word, _)| matches!(*word, "after" | "before"))
                    && let Some(other) = self.view.documents.iter().find(|one| one.file == other).cloned()
                {
                    let pair = if first == "after" { vec![other, document] } else { vec![document, other] };
                    self.run(move |model| {
                        model.link_versions(&pair);
                    });
                } else {
                    return false;
                }
            }
        }
        true
    }

    // Beside the list.

    /// Beside the list when no one item is shown: what to do, or what is chosen.
    pub(crate) fn pane_empty(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let theme = cx.theme().clone();
        let chosen = self.lists.chosen.len();
        let pane = v_flex().id("pane-empty").flex_1().min_w_0().h_full().border_l_1().border_color(theme.border).p_4().pl(px(crate::shell::FOLD_ROOM)).gap_2();
        let said = |text: String| div().id("pane-said").test_support().aria_label(text.clone()).text_color(theme.muted_foreground).child(text);
        match self.view.tab {
            DetailTab::Files if self.view.files.is_empty() => None,
            DetailTab::Files => Some(pane.child(said(if chosen > 1 { format!("{chosen} selected") } else { "Select a file".to_string() })).into_any_element()),
            DetailTab::Documents if self.view.documents.is_empty() => None,
            DetailTab::Documents if chosen > 1 => {
                let documents = self.chosen_documents();
                Some(
                    pane.child(said(format!("{chosen} documents selected")))
                        .children(documents.iter().map(|document| div().text_sm().child(document.name.clone())))
                        .child(
                            h_flex()
                                .gap_2()
                                .child(Button::new("pane-trash").small().label(format!("Move {chosen} Documents to Trash…")).on_click(cx.listener(|this, _, _, cx| this.bar(&"documents-trash".into(), cx))))
                                .child(Button::new("pane-mail").small().label("Send by Email…").on_click(cx.listener(|this, _, _, cx| this.bar(&"documents-mail".into(), cx)))),
                        )
                        .into_any_element(),
                )
            }
            DetailTab::Documents => Some(pane.child(said("Select a document".to_string())).into_any_element()),
            DetailTab::Emails if self.view.emails.is_empty() => None,
            DetailTab::Emails => self.conversation_pane(cx).or_else(|| Some(pane.child(said(if chosen > 1 { format!("{chosen} selected") } else { "Select an email".to_string() })).into_any_element())),
            _ => None,
        }
    }

    /// Above the item shown beside the list: what can be done with it; for a document, its line of versions and
    /// what changed since the version before.
    pub(crate) fn pane_head(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let theme = cx.theme().clone();
        match self.view.tab {
            DetailTab::Files => {
                let [one] = self.lists.chosen.as_slice() else { return None };
                let file = self.view.files.iter().find(|file| &file.file == one)?.clone();
                let (open, finder) = (file.file.clone(), file.file.clone());
                Some(
                    h_flex()
                        .px_3()
                        .py_1()
                        .gap_1()
                        .border_b_1()
                        .border_color(theme.border)
                        .child(Button::new("preview-open").icon(gpui_kit::assets::IconName::ExternalLink).ghost().small().label("Open").on_click(cx.listener(move |this, _, _, cx| {
                            let what = this.model.open_file(Some(&open));
                            this.open(what, cx);
                        })))
                        .child(Button::new("preview-finder").icon(gpui_kit::assets::IconName::FolderOpen).ghost().small().label("Show in Finder").on_click(cx.listener(move |this, _, _, cx| {
                            let what = this.model.show_in_finder(Some(&finder));
                            this.open(what, cx);
                        })))
                        .into_any_element(),
                )
            }
            DetailTab::Documents => {
                let document = self.document_shown()?.clone();
                let key: SharedString = document.file.clone().into();
                let ask = |id: &'static str, label: &'static str, what: &'static str, off: bool, cx: &mut Context<Self>| {
                    let key = key.clone();
                    Button::new(id).when_some(crate::icons::for_button(id), |button, icon| button.icon(icon)).ghost().small().label(label).disabled(off).on_click(cx.listener(move |this, _, _, cx| this.row_do(&RowDo { row: "document".into(), key: key.clone(), what: what.into() }, cx)))
                };
                let origin = if document.is_attachment() { "An attachment of an email" } else if document.is_own_file() { "A file of the node’s folder" } else { "Kept among the documents" };
                let mut line = h_flex().id("document-line").px_3().py_1().gap_1().flex_wrap().border_b_1().border_color(theme.border).child(div().id("document-origin").test_support().aria_label(origin).text_xs().text_color(theme.muted_foreground).child(origin));
                if document.is_attachment() {
                    line = line.child(ask("doc-source", "Show Attachment", "source", false, cx));
                } else if document.is_own_file() {
                    line = line.child(ask("doc-source", "Show in Files", "source", false, cx));
                }
                line = line
                    .child(ask("doc-open", "Open", "open", false, cx))
                    .child(ask("doc-finder", "Show in Finder", "finder", false, cx))
                    .child(ask("doc-rename", "Rename…", "rename", document.is_own_file() || document.is_attachment(), cx))
                    .child(ask("doc-trash", "Move to Trash…", "trash", false, cx));
                let versions = document.line(&self.view.documents);
                let strip = (versions.len() > 1).then(|| {
                    let previous = document.version.as_ref().is_some_and(|version| version.previous.is_some());
                    h_flex()
                        .id("versions")
                        .px_3()
                        .py_1()
                        .gap_1()
                        .flex_wrap()
                        .border_b_1()
                        .border_color(theme.border)
                        .children(versions.iter().map(|step| {
                            let number = step.version.as_ref().map_or(0, |version| version.number);
                            let shown = step.file == document.file;
                            let file = step.file.clone();
                            Button::new(SharedString::from(format!("version-{number}"))).ghost().small().selected(shown).label(format!("v{number} {}", when(Some(step.date())))).on_click(cx.listener(move |this, _, _, cx| {
                                this.lists.chosen = vec![file.clone()];
                                this.lists.anchor = Some(file.clone());
                                this.show_chosen(cx);
                            }))
                        }))
                        .when(previous, |strip| strip.child(Button::new("changes-toggle").ghost().small().selected(self.lists.changes_on).label("Changes").on_click(cx.listener(|this, _, _, cx| this.bar(&"changes".into(), cx)))))
                });
                Some(v_flex().child(line).children(strip).children(self.changes_panel(&document, cx)).into_any_element())
            }
            _ => None,
        }
    }

    // What changed since the version before.

    /// Asks for the comparison of the document in view, when the panel is on and it was not asked yet.
    pub(crate) fn sync_changes(&mut self, cx: &mut Context<Self>) {
        let wanted = self.document_shown().filter(|document| self.lists.changes_on && document.version.as_ref().is_some_and(|version| version.previous.is_some())).cloned();
        let Some(document) = wanted else {
            self.lists.changes = None;
            return;
        };
        if self.lists.changes.as_ref().is_some_and(|changes| changes.of == document.file) {
            return;
        }
        self.lists.changes = Some(Changes { of: document.file.clone(), answer: None, step: None, part: None });
        // After 0.3 s, and only if the document is still the one in view (the Swift app's wait): going through the
        // versions one after the other asks the tool only for the one left in view.
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(std::time::Duration::from_millis(300)).await;
            let _ = this.update(cx, |this, _| {
                if this.lists.changes.as_ref().is_some_and(|changes| changes.of == document.file && changes.answer.is_none()) {
                    this.ask_changes(document);
                }
            });
        })
        .detach();
    }

    fn ask_changes(&mut self, document: SavedDocument) {
        self.later(move |model| {
            let answer = model.version_changes(&document, &[], &[], false, None).map_err(|error| error.message.clone());
            Box::new(move |this, cx| {
                if let Some(changes) = &mut this.lists.changes
                    && changes.of == document.file
                {
                    changes.step = answer.as_ref().ok().and_then(|answer| answer.steps().first().copied());
                    changes.answer = Some(answer);
                    this.load_part(cx);
                }
            })
        });
    }

    /// Reads the text (or the pictures) of the step in view.
    pub(crate) fn load_part(&mut self, cx: &mut Context<Self>) {
        let Some(changes) = &mut self.lists.changes else { return };
        changes.part = None;
        let (Some(step), Some(document)) = (changes.step, self.view.documents.iter().find(|document| document.file == changes.of).cloned()) else {
            cx.notify();
            return;
        };
        let pictures = self.lists.changes_pages;
        self.later(move |model| {
            let part = match step {
                Step::Part(page) => model.version_changes(&document, &[page], &[], pictures, None),
                Step::Gone(page) => model.version_changes(&document, &[], &[page], pictures, None),
                Step::Pair { now, old } => model.version_changes(&document, &[], &[], pictures, Some((now, old))),
            }
            .map_err(|error| error.message.clone());
            Box::new(move |this, cx| {
                if let Some(changes) = &mut this.lists.changes
                    && changes.of == document.file
                    && changes.step == Some(step)
                {
                    changes.part = Some(part);
                    cx.notify();
                }
            })
        });
        cx.notify();
    }

    fn changes_step(&mut self, by: i64, cx: &mut Context<Self>) {
        let Some(changes) = &mut self.lists.changes else { return };
        let Some(Ok(answer)) = &changes.answer else { return };
        let steps = answer.steps();
        if steps.is_empty() {
            return;
        }
        let now = changes.step.and_then(|step| steps.iter().position(|one| *one == step));
        let next = match now {
            Some(at) => (at as i64 + by).rem_euclid(steps.len() as i64) as usize,
            None => 0,
        };
        changes.step = Some(steps[next]);
        self.load_part(cx);
    }

    /// A mark of the strip was clicked: that part is shown; with ⌘, it is compared with the part in view when one
    /// is of this version and the other of the earlier.
    fn mark_clicked(&mut self, clicked: Step, paired: bool, cx: &mut Context<Self>) {
        let Some(changes) = &mut self.lists.changes else { return };
        changes.step = Some(match (paired, changes.step, clicked) {
            (true, Some(Step::Part(now)), Step::Gone(old)) | (true, Some(Step::Gone(old)), Step::Part(now)) => Step::Pair { now, old },
            _ => clicked,
        });
        self.load_part(cx);
    }

    fn changes_panel(&self, document: &SavedDocument, cx: &mut Context<Self>) -> Option<AnyElement> {
        let theme = cx.theme().clone();
        let changes = self.lists.changes.as_ref().filter(|changes| changes.of == document.file)?;
        let said = |id: &'static str, text: String, danger: bool| div().id(id).test_support().aria_label(text.clone()).px_3().py_1().text_sm().text_color(if danger { theme.danger } else { theme.muted_foreground }).child(text);
        let panel = v_flex().id("changes").h(px(self.lists.changes_height)).border_b_1().border_color(theme.border).overflow_y_scroll();
        let answer = match &changes.answer {
            None => return Some(panel.child(said("changes-wait", "Comparing with the version before…".to_string(), false)).into_any_element()),
            Some(Err(problem)) => return Some(panel.child(said("changes-problem", problem.clone(), true)).into_any_element()),
            Some(Ok(answer)) => answer,
        };
        let unit = answer.unit.clone().unwrap_or_else(|| "part".to_string());
        let steps = answer.steps();
        let at = changes.step.and_then(|step| steps.iter().position(|one| *one == step));
        let head = format!(
            "Since v{} · {} · {} changed · {} new · {} removed · {} unchanged{}",
            answer.against.as_ref().and_then(|against| against.number).unwrap_or(0),
            answer.against.as_ref().map(|against| against.name.clone()).unwrap_or_default(),
            answer.changed,
            answer.added,
            answer.removed.len(),
            answer.same,
            if answer.no_text > 0 { format!(" · {} without text", answer.no_text) } else { String::new() }
        );
        let button = |id: &'static str, label: &'static str, what: &'static str, on: bool, cx: &mut Context<Self>| Button::new(id).when_some(crate::icons::for_button(id), |button, icon| button.icon(icon)).ghost().small().selected(on).label(label).on_click(cx.listener(move |this, _, _, cx| this.bar(&what.into(), cx)));
        let mut bar = h_flex().px_3().py_1().gap_1().flex_wrap().child(div().id("changes-head").test_support().aria_label(head.clone()).flex_1().min_w_0().text_xs().child(head));
        if answer.paged {
            bar = bar.child(button("changes-text", "Text", "changes-text", !self.lists.changes_pages, cx)).child(button("changes-pages", "Pages", "changes-pages", self.lists.changes_pages, cx));
        }
        let place = format!("{} of {}", at.map_or(0, |at| at + 1), steps.len());
        bar = bar
            .child(button("changes-prev", "‹", "changes-prev", false, cx))
            .child(div().id("changes-at").test_support().aria_label(place.clone()).text_xs().child(place))
            .child(button("changes-next", "›", "changes-next", false, cx));
        // The other side to compare the part in view with.
        let compare: Vec<(String, String)> = match changes.step {
            Some(Step::Part(now)) => answer.removed.iter().map(|gone| (format!("Removed {unit} {}: {}", gone.page, gone.title), format!("pair:{now}:{}", gone.page))).collect(),
            Some(Step::Gone(old)) => answer.pages.iter().filter(|part| part.state != "same").map(|part| (format!("{unit} {}: {}", part.page, part.title), format!("pair:{}:{old}", part.page))).collect(),
            Some(Step::Pair { now, .. }) => vec![(format!("Show {unit} {now} Alone"), "alone".to_string())],
            None => Vec::new(),
        };
        if !compare.is_empty() {
            bar = bar.child(Button::new("changes-compare").ghost().small().label("Compare With").dropdown_menu(move |menu, _, _| compare.iter().fold(menu, |menu, (label, what)| menu.menu(label.clone(), bar_do(what.clone())))));
        }
        bar = bar
            .child(button("changes-shorter", "−", "changes-shorter", false, cx))
            .child(button("changes-taller", "＋", "changes-taller", false, cx))
            .child(button("changes-close", "✕", "changes", false, cx));
        let in_view = |step: Step| match changes.step {
            Some(Step::Pair { now, old }) => step == Step::Part(now) || step == Step::Gone(old),
            now => now == Some(step),
        };
        let mark = |id: String, label: String, text: String, step: Step, dashed: bool, colour: Hsla, cx: &mut Context<Self>| {
            div()
                .id(SharedString::from(id))
                .test_support()
                .aria_label(label)
                .px_1()
                .rounded_sm()
                .border_1()
                .border_color(colour)
                .when(dashed, |mark| mark.border_dashed())
                .when(in_view(step), |mark| mark.bg(theme.accent))
                .text_xs()
                .child(text)
                .on_click(cx.listener(move |this, event: &ClickEvent, _, cx| this.mark_clicked(step, event.modifiers().platform, cx)))
        };
        let marks = h_flex()
            .id("changes-marks")
            .px_3()
            .gap_1()
            .flex_wrap()
            .children(answer.pages.iter().map(|part| {
                let colour = match part.state.as_str() {
                    "changed" => theme.warning,
                    "new" => theme.success,
                    _ => theme.border,
                };
                mark(format!("mark-{}", part.page), format!("{unit} {} · {}{}", part.page, part.state, if part.empty == Some(true) { " · no text" } else { "" }), part.page.to_string(), Step::Part(part.page), part.empty == Some(true), colour, cx)
            }))
            .children(answer.removed.iter().map(|gone| mark(format!("mark-gone-{}", gone.page), format!("{unit} {} · removed", gone.page), format!("−{}", gone.page), Step::Gone(gone.page), true, theme.danger, cx)));
        let mut panel = panel.child(bar).child(marks);
        if !answer.compared {
            panel = panel.child(said("changes-not-compared", format!("Not compared: {}", answer.reason.clone().unwrap_or_default()), false));
        } else if steps.is_empty() {
            panel = panel.child(said("changes-same", format!("Every {unit} says the same words as in the version before."), false));
        }
        if let Some(note) = &answer.note {
            panel = panel.child(said("changes-note", note.clone(), false));
        }
        match &changes.part {
            None if changes.step.is_some() => panel = panel.child(said("changes-reading", "Reading…".to_string(), false)),
            Some(Err(problem)) => panel = panel.child(said("changes-part-problem", problem.clone(), true)),
            Some(Ok(part)) => panel = panel.child(self.changes_detail(part, changes.step, cx)),
            None => {}
        }
        // Its lower edge is dragged to make it higher or lower (80 … 600, kept); the two buttons do the same in steps.
        let edge = div()
            .id("changes-edge")
            .test_support()
            .aria_label("The edge of the Changes panel")
            .h(px(5.))
            .w_full()
            .cursor_row_resize()
            .bg(theme.border)
            .on_drag(ChangesEdge, |edge, _, _, cx| cx.new(|_| edge.clone()));
        Some(
            v_flex()
                .id("changes-resizable")
                .child(panel)
                .child(edge)
                .on_drag_move(cx.listener(|this, event: &DragMoveEvent<ChangesEdge>, _, cx| {
                    let height = f32::from(event.event.position.y - event.bounds.top()).clamp(80., 600.);
                    if (height - this.lists.changes_height).abs() >= 2. {
                        this.lists.changes_height = height;
                        let _ = memory(cx).save_text(Some(&height.round().to_string()), CHANGES_HEIGHT);
                        cx.notify();
                    }
                }))
                .into_any_element(),
        )
    }

    /// The part in view: its words with what was taken out and put in, or the page before and now as pictures.
    fn changes_detail(&self, part: &VersionChanges, step: Option<Step>, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        // What a reader of the screen is told, and a test reads: taken out as [-…-], put in as {+…+}.
        let spoken = |words: &[WordRun]| {
            words
                .iter()
                .map(|run| match run.kind.as_str() {
                    "removed" => format!("[-{}-]", run.text),
                    "added" => format!("{{+{}+}}", run.text),
                    _ => run.text.clone(),
                })
                .collect::<Vec<_>>()
                .join(" ")
        };
        let (title, words, text, cut, picture, before): Detail = match step {
            Some(Step::Pair { .. }) => match &part.pair {
                Some(pair) => (format!("{} ← {}", pair.title, pair.was_title), Some(pair.words.clone()), pair.text.clone(), pair.cut == Some(true), pair.picture.clone(), pair.picture_before.clone()),
                None => (String::new(), None, String::new(), false, None, None),
            },
            Some(Step::Gone(page)) => match part.removed.iter().find(|gone| gone.page == page) {
                Some(gone) => (gone.title.clone(), None, gone.text.clone().unwrap_or_default(), gone.cut == Some(true), None, gone.picture.clone()),
                None => (String::new(), None, String::new(), false, None, None),
            },
            Some(Step::Part(page)) => match part.pages.iter().find(|one| one.page == page) {
                Some(one) => (one.title.clone(), one.words.clone(), one.text.clone().unwrap_or_default(), one.cut == Some(true), one.picture.clone(), one.picture_before.clone()),
                None => (String::new(), None, String::new(), false, None, None),
            },
            None => (String::new(), None, String::new(), false, None, None),
        };
        let mut detail = v_flex().px_3().py_1().gap_1().child(div().text_xs().font_weight(FontWeight::SEMIBOLD).child(title));
        if self.lists.changes_pages && (picture.is_some() || before.is_some()) {
            let shown = |id: &'static str, label: &'static str, path: Option<String>, cx: &mut Context<Self>| {
                let open = path.clone();
                v_flex().flex_1().min_w_0().gap_1().child(div().text_xs().text_color(theme.muted_foreground).child(label)).children(path.map(|path| {
                    div().id(id).test_support().aria_label(format!("{label}: {path}")).child(img(PathBuf::from(path)).w_full()).on_click(cx.listener(move |this, _, _, cx| {
                        let what = this.model.open_file(open.as_deref());
                        this.open(what, cx);
                    }))
                }))
            };
            return detail.child(h_flex().items_start().gap_2().child(shown("changes-before", "Before", before, cx)).child(shown("changes-now", "Now", picture, cx))).into_any_element();
        }
        let label = words.as_deref().map(spoken).unwrap_or_else(|| text.clone());
        let body = match &words {
            Some(words) => {
                let mut whole = String::new();
                let mut marks: Vec<(std::ops::Range<usize>, HighlightStyle)> = Vec::new();
                for run in words {
                    if !whole.is_empty() {
                        whole.push(' ');
                    }
                    let from = whole.len();
                    whole.push_str(&run.text);
                    match run.kind.as_str() {
                        "removed" => marks.push((from..whole.len(), HighlightStyle { color: Some(theme.danger), strikethrough: Some(StrikethroughStyle { thickness: px(1.), color: Some(theme.danger) }), ..Default::default() })),
                        "added" => marks.push((from..whole.len(), HighlightStyle { background_color: Some(theme.success.opacity(0.25)), ..Default::default() })),
                        _ => {}
                    }
                }
                StyledText::new(whole).with_highlights(marks).into_any_element()
            }
            None => div().child(text).into_any_element(),
        };
        detail = detail.child(div().id("changes-detail").test_support().aria_label(label).text_sm().child(body));
        if cut {
            detail = detail.child(div().text_xs().text_color(theme.muted_foreground).child(format!("Only the start of this {} is compared.", part.unit.clone().unwrap_or_else(|| "part".to_string()))));
        }
        detail.into_any_element()
    }
}

/// What is dragged when the Changes panel's edge is.
#[derive(Clone)]
pub(crate) struct ChangesEdge;

impl Render for ChangesEdge {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
    }
}
