//! The Emails, Attachments and Meetings tabs of a node: the user's folders for emails and attachments, emails by
//! conversation, the order of each list, and what a row's menu asks of the row or of all the chosen rows.

use crate::lists::*;
use crate::shell::{Question, RowDo, Shell, when};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::menu::{ContextMenuExt as _, DropdownMenu as _};
use gpui_kit::assets::IconName;
use gpui_kit::component::{Disableable as _, ActiveTheme as _, Selectable as _, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use std::sync::Arc;
use worktrail_view::document_view::{MailSelection, MailSelectionMessage};
use worktrail_view::format::{self, FormatLocale};
use worktrail_view::memory::{Store as _, StoredValue, ViewMemory};
use worktrail_view::models::*;
use worktrail_view::sheets::{ActiveSheet, DetailTab, MailFolderEdit, MailFolderMode, TrashFile, TrashRequest};
use worktrail_view::threads::{EmailThread, EmailThreads};
use worktrail_view::workspace::AttachmentTarget;

const LOCALE: FormatLocale = FormatLocale::EnGb;

fn bar_do(what: impl Into<String>) -> Box<dyn Action> {
    Box::new(RowDo { row: "bar".into(), key: "".into(), what: what.into().into() })
}

fn memory(cx: &App) -> ViewMemory<Arc<dyn worktrail_view::memory::Store>> {
    ViewMemory::new(cx.global::<crate::keys::Keys>().store.clone())
}

/// A flag of the preferences that is on until the user turns it off.
pub(crate) fn flag_on(cx: &App, key: &str) -> bool {
    let store = cx.global::<crate::keys::Keys>().store.clone();
    store.get(key).is_none() || ViewMemory::new(store).flag(key)
}

/// A conversation's key among the chosen rows: the folder it is listed in and its id.
fn conversation_key(folder: &str, thread: &EmailThread) -> String {
    format!("c|{folder}|{}", thread.id)
}

fn sheet_folder(mode: MailFolderMode, emails: Vec<SavedEmail>, files: Vec<String>) -> ActiveSheet {
    ActiveSheet::MailFolder(MailFolderEdit { mode, emails, files })
}

impl Shell {
    // Emails.

    /// The emails the list shows: without the hidden ones unless they are asked for, or only those.
    fn emails_seen(&self) -> Vec<SavedEmail> {
        let hidden = self.model.show_hidden();
        self.view.emails.iter().filter(|email| if self.lists.only_hidden { email.is_hidden() } else { hidden || !email.is_hidden() }).cloned().collect()
    }

    /// The conversations as they are listed: those of each folder of the user's, then those in no folder.
    pub(crate) fn conversations(&self) -> Vec<(String, EmailThread)> {
        let seen = self.emails_seen();
        let names: Vec<&str> = self.view.mail_folders.iter().map(|folder| folder.name.as_str()).collect();
        let of = |email: &SavedEmail| email.mail_folder.clone().filter(|name| names.contains(&name.as_str())).unwrap_or_default();
        let mut out = Vec::new();
        for name in names.iter().map(|name| name.to_string()).chain([String::new()]) {
            let inside: Vec<SavedEmail> = seen.iter().filter(|email| of(email) == name).cloned().collect();
            out.extend(EmailThreads::group(&inside).into_iter().map(|thread| (name.clone(), thread)));
        }
        out
    }

    /// The emails a chosen row stands for: itself, or all of a conversation.
    pub(crate) fn messages_of(&self, key: &str) -> Vec<SavedEmail> {
        if key.starts_with("c|") {
            return self.conversations().into_iter().find(|(folder, thread)| conversation_key(folder, thread) == key).map(|(_, thread)| thread.messages).unwrap_or_default();
        }
        self.view.emails.iter().filter(|email| email.id() == key).cloned().collect()
    }

    /// The emails a dragged row carries.
    pub(crate) fn email_targets_of(&self, key: &str) -> Vec<SavedEmail> {
        self.messages_of(key)
    }

    /// The emails something asked of a row is done to.
    fn email_targets(&self, key: &str) -> Vec<SavedEmail> {
        let mut out: Vec<SavedEmail> = Vec::new();
        for one in self.targets(key) {
            for email in self.messages_of(&one) {
                if !out.iter().any(|had| had.id() == email.id()) {
                    out.push(email);
                }
            }
        }
        out
    }

    /// The conversation chosen as a whole, when one is.
    pub(crate) fn conversation_shown(&self) -> Option<(String, EmailThread)> {
        let [one] = self.lists.chosen.as_slice() else { return None };
        if self.view.tab != DetailTab::Emails || !one.starts_with("c|") {
            return None;
        }
        self.conversations().into_iter().find(|(folder, thread)| &conversation_key(folder, thread) == one)
    }

    /// What is chosen among the emails, told to the assistant: "this email", "this conversation".
    pub(crate) fn tell_mail_selection(&self) {
        let selection = match self.lists.chosen.as_slice() {
            [one] if self.view.tab == DetailTab::Emails => {
                let messages = self.messages_of(one);
                (!messages.is_empty()).then(|| {
                    MailSelection::new(
                        if one.starts_with("c|") { "conversation" } else { "email" },
                        messages.iter().map(|email| MailSelectionMessage { node: email.node.clone(), key: email.key.clone(), subject: email.subject.clone(), from: email.from.as_ref().map(Person::display).unwrap_or_default(), sent: email.sent.clone() }).collect(),
                    )
                })
            }
            _ => None,
        };
        self.run(move |model| model.set_mail_selection(selection));
    }

    fn folder_row(&self, ix: usize, folder: &MailFolder, count: i64, cx: &mut Context<Self>) -> AnyElement {
        let open = self.lists.folders_open.contains(&folder.name);
        let mut row = Row::new("mailfolder", ix, folder.name.clone(), folder.name.clone());
        row.label = format!("{} · {count} · {}", folder.name, if open { "open" } else { "closed" });
        row.facts = count.to_string();
        row.lead = Some(if open { "▾" } else { "▸" });
        row.toggle = true;
        row.selectable = false;
        row.takes = true;
        row.menu = vec![(format!("Rename “{}”…", folder.name), "rename".into()), (format!("Remove “{}”…", folder.name), "remove".into()), (String::new(), String::new()), ("New Folder…".into(), "new".into())];
        self.row(row, cx)
    }

    /// The items that file what is chosen: each folder, none, a new one.
    fn filing_items(&self, now: &str) -> Vec<(String, String)> {
        let mut items: Vec<(String, String)> = self.view.mail_folders.iter().filter(|folder| folder.name != now).map(|folder| (format!("Move to Folder\t“{}”", folder.name), format!("move:{}", folder.name))).collect();
        if !now.is_empty() {
            items.push(("Move to Folder\tNo Folder".into(), "move:".into()));
        }
        items.push(("Move to Folder\tNew Folder…".into(), "move-new".into()));
        items
    }

    pub(crate) fn emails_tab(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let said = |id: &'static str, text: &str| div().id(id).test_support().aria_label(text.to_string()).p_4().text_color(theme.muted_foreground).child(text.to_string());
        let hidden = self.view.emails.iter().filter(|email| email.is_hidden()).count();
        let invitations = self.view.emails.iter().filter(|email| email.meeting_request == Some(true) && !email.is_hidden()).count();
        let (showing, only) = (self.model.show_hidden(), self.lists.only_hidden);
        let conversations = self.conversations();
        let several = conversations.iter().any(|(_, thread)| thread.messages.len() > 1);
        let oldest = self.lists.emails_oldest_first;
        let click = |id: &'static str, label: &'static str, what: &'static str, cx: &mut Context<Self>| Button::new(id).when_some(crate::icons::for_button(id), |button, icon| button.icon(icon)).ghost().small().label(label).on_click(cx.listener(move |this, _, _, cx| this.bar(&what.into(), cx)));
        let bar = h_flex()
            .id("emails-bar")
            .px_3()
            .py_1()
            .gap_1()
            .flex_wrap()
            .border_b_1()
            .border_color(theme.border)
            .child(click("emails-new-folder", "New Folder…", "mail-new-folder", cx))
            .when(several, |bar| bar.child(click("emails-expand", "Expand All", "emails-expand", cx)).child(click("emails-collapse", "Collapse All", "emails-collapse", cx)))
            .child(click("emails-order", if oldest { "Oldest First" } else { "Newest First" }, "emails-order", cx))
            .child(Button::new("emails-hidden").ghost().small().label(if only { "Hidden: Only" } else { "Hidden" }).dropdown_menu(move |menu, _, _| {
                let mut menu = menu.menu_with_check(format!("Show Hidden ({hidden})"), showing, bar_do("show-hidden")).menu_with_check("Show Only the Hidden", only, bar_do("only-hidden"));
                if invitations > 0 {
                    menu = menu.separator().menu(format!("Hide the {invitations} Invitation(s)"), bar_do("hide-invitations"));
                }
                if hidden > 0 {
                    menu = menu.separator().menu("Show All Again", bar_do("show-all"));
                }
                menu
            }))
            .child(click("emails-clean", "Clean Disclaimers…", "emails-clean", cx))
            .child(click("emails-add", "Add Email…", "emails-add", cx));
        if self.view.emails.is_empty() && self.view.mail_folders.is_empty() {
            *self.lists.listed.borrow_mut() = Arc::new(Vec::new());
            return v_flex().child(bar).child(said("emails-none", "No emails saved")).into_any_element();
        }
        let mut listed: Vec<String> = Vec::new();
        let mut rows: Vec<AnyElement> = Vec::new();
        let place = |email: &SavedEmail| self.view.emails.iter().position(|one| one.id() == email.id()).unwrap_or(0);
        let detail_path = self.view.detail.as_ref().map(|detail| detail.path.clone()).unwrap_or_default();
        let email_row = |email: &SavedEmail, depth: usize, nested: bool, listed: &mut Vec<String>, cx: &mut Context<Self>| {
            let many = self.many(&email.id());
            let from = email.from.as_ref().map(Person::display).unwrap_or_default();
            let marks = String::new();
            let elsewhere = if email.node != detail_path { format!(" · {}", email.node) } else { String::new() };
            let mut items = vec![(if email.note.is_some() { "Edit Note…" } else { "Add Note…" }.to_string(), "note".to_string()), ("Show in Finder".into(), "finder".into()), (String::new(), String::new())];
            items.extend(self.filing_items(email.mail_folder.as_deref().unwrap_or("")));
            items.push((String::new(), String::new()));
            items.push((if email.is_hidden() { "Show Again" } else { "Hide" }.into(), if email.is_hidden() { "show" } else { "hide" }.into()));
            items.push(("Clean Disclaimers…".into(), "clean".into()));
            items.push((String::new(), String::new()));
            items.push((if many > 1 { format!("Move {many} to Trash…") } else { "Move to Trash…".to_string() }, "trash".into()));
            let mut row = Row::new("email", place(email), email.id(), if nested { from.clone() } else { email.subject.clone() });
            row.label = email.subject.clone();
            row.facts = if nested { format!("{marks}{}{elsewhere}", when(email.sent.as_deref())) } else { format!("{marks}{from} · {}{elsewhere}", when(email.sent.as_deref())) };
            if email.note.is_some() {
                row.badges.push((IconName::StickyNote, "a note", None));
            }
            if email.meeting_request == Some(true) {
                row.badges.push((IconName::Calendar, "an invitation", None));
            }
            if email.is_hidden() {
                row.badges.push((IconName::EyeOff, "hidden", None));
            }
            if !email.attachments.is_empty() {
                row.badges.push((IconName::Paperclip, "attachments", Some(email.attachments.len())));
            }
            row.depth = depth;
            row.dim = email.is_hidden();
            row.menu = items;
            listed.push(email.id());
            self.row(row, cx)
        };
        let conversation_rows = |folder: &str, depth: usize, rows: &mut Vec<AnyElement>, listed: &mut Vec<String>, cx: &mut Context<Self>| {
            let mut any = false;
            for (ix, (_, thread)) in conversations.iter().enumerate().filter(|(_, (of, _))| of == folder) {
                any = true;
                if let [one] = thread.messages.as_slice() {
                    rows.push(email_row(one, depth, false, listed, cx));
                    continue;
                }
                let key = conversation_key(folder, thread);
                let open = self.lists.emails_open.contains(&key);
                let mut people: Vec<String> = Vec::new();
                for message in &thread.messages {
                    let name = message.from.as_ref().map(Person::display).unwrap_or_default();
                    if !name.is_empty() && !people.contains(&name) {
                        people.push(name);
                    }
                }
                let all_hidden = thread.messages.iter().all(SavedEmail::is_hidden);
                let mut items = self.filing_items(folder);
                items.push((String::new(), String::new()));
                items.push((if all_hidden { "Show Its Hidden Messages Again" } else { "Hide the Conversation" }.into(), if all_hidden { "show" } else { "hide" }.into()));
                items.push(("Clean Disclaimers…".into(), "clean".into()));
                let mut row = Row::new("conversation", ix, key.clone(), thread.subject.clone());
                row.label = format!("{} · {} messages · {}", thread.subject, thread.messages.len(), if open { "open" } else { "closed" });
                row.facts = format!("{} · {} · {}", thread.messages.len(), people.join(", "), when(Some(thread.latest())));
                row.depth = depth;
                row.lead = Some(if open { "▾" } else { "▸" });
                row.toggle = true;
                row.menu = items;
                listed.push(key);
                rows.push(self.row(row, cx));
                if open {
                    for message in EmailThreads::shown(&thread.messages, !oldest) {
                        rows.push(email_row(&message, depth + 1, true, listed, cx));
                    }
                }
            }
            any
        };
        for (ix, folder) in self.view.mail_folders.iter().enumerate() {
            let count = self.view.emails.iter().filter(|email| email.mail_folder.as_deref() == Some(folder.name.as_str())).count() as i64;
            rows.push(self.folder_row(ix, folder, count, cx));
            if self.lists.folders_open.contains(&folder.name) && !conversation_rows(&folder.name, 1, &mut rows, &mut listed, cx) {
                rows.push(div().id(SharedString::from(format!("mailfolder-{ix}-empty"))).test_support().aria_label("Empty: drag emails here").pl(px(40.)).h(px(26.)).text_xs().text_color(theme.muted_foreground).child("Empty: drag emails here").into_any_element());
            }
        }
        conversation_rows("", 0, &mut rows, &mut listed, cx);
        *self.lists.listed.borrow_mut() = Arc::new(listed);
        v_flex().child(bar).children(rows).into_any_element()
    }

    /// What a tab's bar asked of the mail lists. False: not one of these.
    pub(crate) fn mail_bar(&mut self, what: &str, cx: &mut Context<Self>) -> bool {
        match what {
            "emails-add" => self.add_emails(cx),
            "mail-new-folder" => self.run(|model| model.set_sheet(Some(sheet_folder(MailFolderMode::New, Vec::new(), Vec::new())))),
            "emails-expand" => {
                self.lists.emails_open = self.conversations().iter().filter(|(_, thread)| thread.messages.len() > 1).map(|(folder, thread)| conversation_key(folder, thread)).collect();
                self.remember_set(EMAILS_OPEN, &self.lists.emails_open, cx);
            }
            "emails-collapse" => {
                // What was chosen inside a conversation is the conversation now.
                let conversations = self.conversations();
                let moved: Vec<String> = self.lists.chosen.iter().map(|key| conversations.iter().find(|(_, thread)| thread.messages.len() > 1 && thread.messages.iter().any(|message| &message.id() == key)).map_or(key.clone(), |(folder, thread)| conversation_key(folder, thread))).collect();
                self.lists.emails_open.clear();
                self.remember_set(EMAILS_OPEN, &self.lists.emails_open, cx);
                if moved != self.lists.chosen {
                    self.lists.chosen = moved;
                    self.lists.chosen.dedup();
                    self.show_chosen(cx);
                }
            }
            "emails-order" => {
                self.lists.emails_oldest_first = !self.lists.emails_oldest_first;
                let _ = memory(cx).save_flag(self.lists.emails_oldest_first, EMAILS_OLDEST);
            }
            "only-hidden" => self.lists.only_hidden = !self.lists.only_hidden,
            "hide-invitations" => {
                let invitations: Vec<SavedEmail> = self.view.emails.iter().filter(|email| email.meeting_request == Some(true) && !email.is_hidden()).cloned().collect();
                self.run(move |model| {
                    model.hide_emails(&invitations, true);
                });
            }
            "show-all" => {
                let hidden: Vec<SavedEmail> = self.view.emails.iter().filter(|email| email.is_hidden()).cloned().collect();
                self.run(move |model| {
                    model.hide_emails(&hidden, false);
                });
            }
            "emails-clean" => {
                let (emails, scope) = (self.emails_seen(), self.view.detail.as_ref().map(|detail| detail.title.clone()));
                self.ask_clean(emails, scope);
            }
            "conversation-clean" => {
                // The conversation read, whether it or one of its messages is chosen.
                if let Some(thread) = self.reader_thread() {
                    self.ask_clean(thread.messages, None);
                }
            }
            "attachments-history" => self.lists.attachments_history = !self.lists.attachments_history,
            "meetings-order" => {
                self.lists.meetings_newest = !self.lists.meetings_newest;
                // Written whatever it is: it starts on, so a missing entry cannot stand for off.
                let _ = cx.global::<crate::keys::Keys>().store.put(MeetingOrder::KEY, StoredValue::Flag(self.lists.meetings_newest));
            }
            _ => {
                let Some(column) = what.strip_prefix("sort-attachments-").and_then(AttachmentColumn::from_raw_value) else { return false };
                // The same column again turns the order round.
                let sort = match self.lists.attachments_sort {
                    Some(now) if now.column == column => AttachmentSort::new(column, !now.ascending),
                    _ => AttachmentSort::new(column, true),
                };
                self.lists.attachments_sort = Some(sort);
                let _ = memory(cx).save_text(Some(&sort.text()), ATTACHMENTS_SORT);
            }
        }
        true
    }

    /// What a row of the mail lists was asked. False: the window's older answers take it.
    pub(crate) fn mail_do(&mut self, list: &str, key: &str, what: &str, cx: &mut Context<Self>) -> bool {
        match list {
            "mailfolder" => {
                let Some(folder) = self.view.mail_folders.iter().find(|folder| folder.name == key).cloned() else { return true };
                match what {
                    "toggle" => {
                        if !self.lists.folders_open.remove(key) {
                            self.lists.folders_open.insert(key.to_string());
                        }
                        self.remember_set(FOLDERS_OPEN, &self.lists.folders_open, cx);
                        cx.notify();
                    }
                    "rename" => self.run(move |model| model.set_sheet(Some(sheet_folder(MailFolderMode::Rename(folder.name), Vec::new(), Vec::new())))),
                    "remove" => self.run(move |model| model.set_sheet(Some(sheet_folder(MailFolderMode::Remove(folder), Vec::new(), Vec::new())))),
                    "new" => self.run(|model| model.set_sheet(Some(sheet_folder(MailFolderMode::New, Vec::new(), Vec::new())))),
                    _ => {}
                }
                true
            }
            "conversation" | "email" => {
                let emails = self.email_targets(key);
                match what {
                    "toggle" if list == "conversation" => {
                        if self.lists.emails_open.remove(key) {
                            // What was chosen inside it is the conversation now.
                            let inside: Vec<String> = self.messages_of(key).iter().map(SavedEmail::id).collect();
                            if self.lists.chosen.iter().any(|one| inside.contains(one)) {
                                self.lists.chosen = vec![key.to_string()];
                                self.show_chosen(cx);
                            }
                        } else {
                            self.lists.emails_open.insert(key.to_string());
                        }
                        self.remember_set(EMAILS_OPEN, &self.lists.emails_open, cx);
                        cx.notify();
                    }
                    "hide" | "show" => {
                        let hide = what == "hide";
                        let emails: Vec<SavedEmail> = emails.into_iter().filter(|email| email.is_hidden() != hide).collect();
                        self.run(move |model| {
                            model.hide_emails(&emails, hide);
                        });
                    }
                    "clean" => self.ask_clean(emails, None),
                    "restore" => {
                        if let Some(email) = emails.into_iter().next() {
                            self.run(move |model| {
                                model.restore_text(&email);
                            });
                        }
                    }
                    "move-new" => self.run(move |model| model.set_sheet(Some(sheet_folder(MailFolderMode::New, emails, Vec::new())))),
                    _ => {
                        let Some(folder) = what.strip_prefix("move:") else { return false };
                        let folder = (!folder.is_empty()).then(|| folder.to_string());
                        self.run(move |model| {
                            model.move_emails(&emails, folder.as_deref());
                        });
                    }
                }
                true
            }
            "attachment" => {
                let keys = self.targets(key);
                let chosen: Vec<SavedAttachment> = self.view.attachments.iter().filter(|attachment| keys.contains(&attachment.file)).cloned().collect();
                let files: Vec<String> = chosen.iter().map(|attachment| attachment.file.clone()).collect();
                let Some(attachment) = self.view.attachments.iter().find(|attachment| attachment.file == key).cloned() else { return true };
                let place = |target: AttachmentTarget, files: Vec<String>, this: &Self| {
                    this.run(move |model| {
                        model.move_attachments(&files, &target);
                    })
                };
                match what {
                    "show-email" => self.run(move |model| model.show_email_of(&attachment)),
                    "mark" | "unmark" => {
                        let document = what == "mark";
                        self.run(move |model| {
                            model.mark_attachments(&files, document);
                        });
                    }
                    "history" | "back" => {
                        let archive = what == "history";
                        self.run(move |model| {
                            model.archive_attachments(&files, archive);
                        });
                    }
                    "trash" => {
                        let files = chosen.iter().map(|attachment| TrashFile { node: attachment.node.clone(), name: attachment.name.clone(), file: attachment.file.clone() }).collect();
                        self.run(move |model| model.ask_trash(TrashRequest::Attachments(files)));
                    }
                    "move-with-email" => place(AttachmentTarget::WithEmail, files, self),
                    "move-none" => place(AttachmentTarget::None, files, self),
                    "move-new" => self.run(move |model| model.set_sheet(Some(sheet_folder(MailFolderMode::New, Vec::new(), files)))),
                    _ => {
                        let Some(folder) = what.strip_prefix("move:") else { return false };
                        place(AttachmentTarget::Folder(folder.to_string()), files, self);
                    }
                }
                true
            }
            "meeting" => {
                let Some(meeting) = self.view.meetings.iter().find(|meeting| format!("{}|{}", meeting.node, meeting.folder) == key).cloned() else { return true };
                match what {
                    "minutes" => {
                        let what = self.model.open_file(meeting.minutes.as_deref());
                        self.open(what, cx);
                    }
                    "folder" => {
                        let what = self.model.open_file(meeting.path.as_deref());
                        self.open(what, cx);
                    }
                    "studio" => self.run(move |model| {
                        model.open_in_studio(&meeting);
                    }),
                    "move-back" => self.run(move |model| {
                        model.move_recording(&meeting, true);
                    }),
                    "move-in" => {
                        self.asking = Some(Question::Recording(meeting));
                        cx.notify();
                    }
                    _ => {
                        let Some(file) = what.strip_prefix("transcript:") else { return false };
                        if meeting.transcripts.as_ref().is_some_and(|files| files.iter().any(|one| one == file)) {
                            let what = self.model.open_file(Some(file));
                            self.open(what, cx);
                        }
                    }
                }
                true
            }
            _ => false,
        }
    }

    /// Beside the list when a whole conversation is chosen: its subject, its messages, each to be read by a click.
    /// The conversation in the reader: a conversation chosen, or a message chosen that is one of several.
    pub(crate) fn reader_thread(&self) -> Option<EmailThread> {
        if let Some((_, thread)) = self.conversation_shown() {
            return Some(thread);
        }
        let [one] = self.lists.chosen.as_slice() else { return None };
        if self.view.tab != DetailTab::Emails {
            return None;
        }
        self.conversations().into_iter().map(|(_, thread)| thread).find(|thread| thread.messages.len() > 1 && thread.messages.iter().any(|message| &message.id() == one))
    }

    /// A conversation read whole (the Swift app's reader): every message a card whose head opens and closes it, open
    /// ones with their text; the message chosen in the list has its card's buttons and is scrolled to.
    pub(crate) fn conversation_pane(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let theme = cx.theme().clone();
        let thread = self.reader_thread()?;
        let oldest = self.lists.emails_oldest_first;
        let head = format!("{} · {} messages", thread.subject, thread.messages.len());
        let messages = EmailThreads::shown(&thread.messages, !oldest);
        // The texts not read yet are read away from the window's thread, once.
        let missing: Vec<String> = {
            let bodies = self.bodies.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
            let mut asked = self.bodies_asked.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
            messages.iter().map(|message| std::path::Path::new(&message.folder).join(&message.body).to_string_lossy().into_owned()).filter(|path| !bodies.contains_key(path) && asked.insert(path.clone())).collect()
        };
        if !missing.is_empty() {
            let (bodies, read) = (self.bodies.clone(), cx.background_spawn(async move { missing.into_iter().map(|path| { let text = std::fs::read_to_string(&path).unwrap_or_default(); (path, Arc::new(text)) }).collect::<Vec<_>>() }));
            cx.spawn(async move |this, cx| {
                let read = read.await;
                bodies.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).extend(read);
                let _ = this.update(cx, |_, cx| cx.notify());
            })
            .detach();
        }
        // Brought into view once: the message chosen in the list.
        if self.lists.reader_scroll_to.replace(false)
            && let Some(at) = self.lists.reader_focus.as_ref().and_then(|focus| messages.iter().position(|message| &message.id() == focus))
        {
            self.lists.reader_scroll.scroll_to_item(at);
        }
        let people = |people: &[Person]| people.iter().map(Person::display).collect::<Vec<_>>().join(", ");
        let mut cards = v_flex().id("conversation-cards").flex_1().min_h_0().overflow_y_scroll().track_scroll(&self.lists.reader_scroll);
        for (ix, message) in messages.iter().enumerate() {
            let id = message.id();
            let open = self.lists.reader_open.contains(&id) || messages.len() == 1;
            let focused = self.lists.reader_focus.as_deref() == Some(id.as_str());
            let from = message.from.as_ref().map(Person::display).unwrap_or_else(|| "(unknown sender)".to_string());
            let under = if open {
                format!("to {}{}", people(&message.to), if message.cc.is_empty() { String::new() } else { format!(" · cc {}", people(&message.cc)) })
            } else {
                message.text.as_deref().unwrap_or("").chars().take(200).collect()
            };
            let said = format!("{from} · {}{}", when(message.sent.as_deref()), if open { " · open" } else { " · closed" });
            let toggled = id.clone();
            let head_row = h_flex()
                .id(("conversation-message", ix))
                .test_support()
                .aria_label(said)
                .items_start()
                .gap_2()
                .px_3()
                .py_2()
                .cursor_pointer()
                .child(crate::icons::icon(if open { IconName::ChevronDown } else { IconName::ChevronRight }).xsmall().text_color(theme.muted_foreground))
                .child(v_flex().flex_1().min_w_0().child(div().truncate().font_weight(FontWeight::SEMIBOLD).child(from)).child(div().text_sm().text_color(theme.muted_foreground).when(!open, |line| line.truncate()).child(under)))
                .when(!message.attachments.is_empty(), |row| row.child(h_flex().gap(px(2.)).text_xs().text_color(theme.muted_foreground).child(crate::icons::icon(IconName::Paperclip).xsmall()).child(message.attachments.len().to_string())))
                .child(div().flex_none().text_xs().text_color(theme.muted_foreground).child(when(message.sent.as_deref())))
                .on_click(cx.listener(move |this, _, _, cx| {
                    if !this.lists.reader_open.remove(&toggled) {
                        this.lists.reader_open.insert(toggled.clone());
                    }
                    cx.notify();
                }));
            let mut card = v_flex().border_b_1().border_color(theme.border).when(message.is_hidden(), |card| card.opacity(0.55)).child(head_row);
            if open {
                let path = std::path::Path::new(&message.folder).join(&message.body).to_string_lossy().into_owned();
                let text = self.bodies.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).get(&path).cloned();
                // The message chosen in the list has its card (what can be done with it) and plain ids; the others
                // their note and attachments.
                let suffix = if focused { String::new() } else { format!("-{ix}") };
                let mut inside = v_flex().px_3().pb_3().gap_2();
                if focused {
                    inside = inside.child(self.email_card_for(message, cx));
                } else {
                    if let Some(note) = &message.note {
                        inside = inside.child(div().text_sm().child(format!("Note: {note}")));
                    }
                    if !message.attachments.is_empty() {
                        inside = inside.child(h_flex().gap_1().flex_wrap().children(message.attachments.iter().enumerate().map(|(n, attachment)| {
                            let (name, file) = (attachment.name.clone(), attachment.file.clone());
                            Button::new(SharedString::from(format!("message-{ix}-attachment-{n}"))).small().icon(IconName::Paperclip).label(format!("{} · {}", attachment.name, format::size(attachment.size, LOCALE))).disabled(file.is_none()).on_click(cx.listener(move |this, _, _, cx| {
                                if let Some(file) = &file {
                                    let _ = &name;
                                    let what = this.model.open_file(Some(file));
                                    this.open(what, cx);
                                }
                            }))
                        })));
                    }
                }
                inside = inside.child(match text {
                    Some(text) => self.email_body(Some(message.clone()), &text, &suffix, false, cx),
                    None => h_flex().gap_2().text_sm().text_color(theme.muted_foreground).child(gpui_kit::component::spinner::Spinner::new().xsmall()).child("Reading…").into_any_element(),
                });
                card = card.child(inside);
            }
            cards = cards.child(card);
        }
        Some(
            v_flex()
                .id("conversation")
                .flex_1()
                .min_w_0()
                .h_full()
                .border_l_1()
                .border_color(theme.border)
                .child(
                    h_flex()
                        .px_3()
                        .py_1()
                        .gap_1()
                        .border_b_1()
                        .border_color(theme.border)
                        .child(div().id("conversation-title").test_support().aria_label(head.clone()).flex_1().min_w_0().truncate().text_lg().font_weight(FontWeight::SEMIBOLD).child(head))
                        .child(Button::new("conversation-order").ghost().small().label(if oldest { "Oldest First" } else { "Newest First" }).on_click(cx.listener(|this, _, _, cx| {
                            // The message chosen stays in view when the order turns.
                            this.lists.reader_scroll_to.set(true);
                            this.bar(&"emails-order".into(), cx)
                        })))
                        .child(Button::new("conversation-clean").ghost().small().label("Clean Disclaimers…").on_click(cx.listener(|this, _, _, cx| this.bar(&"conversation-clean".into(), cx)))),
                )
                .child(cards)
                .into_any_element(),
        )
    }

    // Attachments.

    pub(crate) fn attachments_tab(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let sort = self.lists.attachments_sort;
        let proposals = self.view.attachment_proposals.len();
        let mut bar = h_flex().id("attachments-bar").px_3().py_1().gap_1().flex_wrap().border_b_1().border_color(theme.border).child(Button::new("attachments-new-folder").icon(gpui_kit::assets::IconName::FolderPlus).ghost().small().label("New Folder…").on_click(cx.listener(|this, _, _, cx| this.bar(&"mail-new-folder".into(), cx))));
        // Older versions the tool proposes for History: the button is there only when there are any.
        if proposals > 0 {
            bar = bar.child(Button::new("attachments-review").ghost().small().label(format!("Review Old Versions ({proposals})…")).on_click(cx.listener(|this, _, _, _| this.run(|model| model.set_sheet(Some(ActiveSheet::AttachmentReview))))));
        }
        if self.view.attachments.is_empty() && self.view.mail_folders.is_empty() {
            *self.lists.listed.borrow_mut() = Arc::new(Vec::new());
            return v_flex().child(bar).child(div().id("attachments-none").test_support().aria_label("No attachments").p_4().text_color(theme.muted_foreground).child("No attachments")).into_any_element();
        }
        // The columns: a click on one sorts by it, again turns the order round.
        let columns = h_flex().id("attachments-columns").px_3().gap_1().border_b_1().border_color(theme.border).children([AttachmentColumn::Name, AttachmentColumn::Size, AttachmentColumn::Email, AttachmentColumn::From, AttachmentColumn::Sent, AttachmentColumn::Node].into_iter().map(|column| {
            let on = sort.filter(|sort| sort.column == column);
            let title = match column {
                AttachmentColumn::Name => "Name",
                AttachmentColumn::Size => "Size",
                AttachmentColumn::Email => "Email",
                AttachmentColumn::From => "From",
                AttachmentColumn::Sent => "Sent",
                AttachmentColumn::Node => "Node",
                AttachmentColumn::Folder => "Folder",
            };
            let what = format!("sort-attachments-{}", column.raw_value());
            Button::new(SharedString::from(format!("attachments-by-{}", column.raw_value()))).ghost().small().selected(on.is_some()).label(match on {
                Some(sort) if sort.ascending => format!("{title} ↑"),
                Some(_) => format!("{title} ↓"),
                None => title.to_string(),
            }).on_click(cx.listener(move |this, _, _, cx| this.bar(&what.clone().into(), cx)))
        }));
        let ordered: Vec<SavedAttachment> = match sort {
            Some(sort) => sort.sorted(&self.view.attachments),
            None => self.view.attachments.clone(),
        };
        let names: Vec<&str> = self.view.mail_folders.iter().map(|folder| folder.name.as_str()).collect();
        let mut listed: Vec<String> = Vec::new();
        let mut rows: Vec<AnyElement> = Vec::new();
        let attachment_row = |attachment: &SavedAttachment, depth: usize, listed: &mut Vec<String>, cx: &mut Context<Self>| {
            let many = self.many(&attachment.file);
            let n = |one: &str, several: &str| if many > 1 { several.replace("{n}", &many.to_string()) } else { one.to_string() };
            let ix = self.view.attachments.iter().position(|one| one.file == attachment.file).unwrap_or(0);
            let mut items = menu(&[("Open", "open"), ("Show in Finder", "finder")]);
            if many < 2 {
                items.push(("Show Email".into(), "show-email".into()));
                items.push((if attachment.note.is_some() { "Edit Note…" } else { "Add Note…" }.into(), "note".into()));
            }
            items.push((String::new(), String::new()));
            items.push(if attachment.is_document() { (n("Not a Document", "Not Documents"), "unmark".to_string()) } else { (n("Mark as Document", "Mark {n} as Documents"), "mark".to_string()) });
            items.push((String::new(), String::new()));
            for folder in self.view.mail_folders.iter().filter(|folder| folder.name != attachment.folder_name()) {
                items.push((format!("Move to Folder\t“{}”", folder.name), format!("move:{}", folder.name)));
            }
            items.push(("Move to Folder\tWith Its Email".into(), "move-with-email".into()));
            items.push(("Move to Folder\tNo Folder".into(), "move-none".into()));
            items.push(("Move to a New Folder…".into(), "move-new".into()));
            items.push((String::new(), String::new()));
            items.push(if attachment.is_archived() { ("Move Back From History".to_string(), "back".to_string()) } else { ("Move to History".to_string(), "history".to_string()) });
            items.push((String::new(), String::new()));
            items.push((n("Move to Trash…", "Move {n} to Trash…"), "trash".into()));
            let mut row = Row::new("attachment", ix, attachment.file.clone(), attachment.name.clone());
            if attachment.is_document() {
                row.badges.push((IconName::FileText, "a document", None));
            }
            if attachment.note.is_some() {
                row.badges.push((IconName::StickyNote, "a note", None));
            }
            if attachment.own_folder == Some(true) {
                row.badges.push((IconName::Pin, "filed apart from its email", None));
            }
            // Its email's subject: a click shows the email in Emails.
            if many < 2 {
                row.link = Some((attachment.subject().to_string(), "show-email".to_string()));
            }
            row.facts = format!("{} · {} · {} · {} · {}", format::size(attachment.size, LOCALE), attachment.subject(), attachment.sender(), when(Some(attachment.sent())), attachment.node);
            row.depth = depth;
            row.dim = attachment.is_archived();
            row.menu = items;
            listed.push(attachment.file.clone());
            self.row(row, cx)
        };
        for (ix, folder) in self.view.mail_folders.iter().enumerate() {
            let inside: Vec<&SavedAttachment> = ordered.iter().filter(|attachment| !attachment.is_archived() && attachment.folder_name() == folder.name).collect();
            rows.push(self.folder_row(ix, folder, inside.len() as i64, cx));
            if self.lists.folders_open.contains(&folder.name) {
                for attachment in inside {
                    rows.push(attachment_row(attachment, 1, &mut listed, cx));
                }
            }
        }
        for attachment in ordered.iter().filter(|attachment| !attachment.is_archived() && !names.contains(&attachment.folder_name())) {
            rows.push(attachment_row(attachment, 0, &mut listed, cx));
        }
        let history: Vec<&SavedAttachment> = ordered.iter().filter(|attachment| attachment.is_archived()).collect();
        if !history.is_empty() {
            let open = self.lists.attachments_history;
            let mut row = Row::new("attachments-history", 0, "history", format!("History ({})", history.len()));
            row.id = "attachments-history".to_string();
            row.lead = Some(if open { "▾" } else { "▸" });
            row.toggle = true;
            row.selectable = false;
            row.menu = menu(&[("Move All Back From History", "back-all")]);
            rows.push(self.row(row, cx));
            if open {
                for attachment in history {
                    rows.push(attachment_row(attachment, 1, &mut listed, cx));
                }
            }
        }
        *self.lists.listed.borrow_mut() = Arc::new(listed);
        // The empty space under the rows has its own menu: a new folder.
        v_flex()
            .id("attachments-list")
            .child(bar)
            .child(columns)
            .children(rows)
            .child(div().id("attachments-space").test_support().aria_label("The space under the attachments").min_h(px(120.)).context_menu(|menu, _, _| menu.menu("New Folder…", bar_do("mail-new-folder"))))
            .into_any_element()
    }

    // Meetings.

    pub(crate) fn meetings_tab(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let newest = self.lists.meetings_newest;
        let bar = h_flex()
            .px_3()
            .py_1()
            .gap_1()
            .border_b_1()
            .border_color(theme.border)
            .child(Button::new("meetings-link").icon(gpui_kit::assets::IconName::Link).ghost().small().label("Link Meeting…").on_click(cx.listener(|this, _, _, _| this.run(|model| model.set_sheet(Some(ActiveSheet::LinkMeeting))))))
            .child(Button::new("meetings-order").ghost().small().label(if newest { "Newest First" } else { "Oldest First" }).on_click(cx.listener(|this, _, _, cx| this.bar(&"meetings-order".into(), cx))))
            .child(Button::new("meetings-refresh").icon(gpui_kit::assets::IconName::RefreshCw).loading(self.view.working > 0).ghost().small().label(if self.view.working > 0 { "Reading…" } else { "Refresh" }).on_click(cx.listener(|this, _, _, _| this.run(|model| model.reload_meetings()))));
        if self.view.meetings.is_empty() {
            *self.lists.listed.borrow_mut() = Arc::new(Vec::new());
            return v_flex().child(bar).child(div().id("meetings-none").test_support().aria_label("No meetings linked").p_3().text_sm().text_color(theme.muted_foreground).child("No meetings linked")).into_any_element();
        }
        let detail_path = self.view.detail.as_ref().map(|detail| detail.path.clone()).unwrap_or_default();
        let ordered = MeetingOrder::sorted(&self.view.meetings, newest, |meeting| meeting.date.clone());
        let mut listed = Vec::new();
        let rows: Vec<AnyElement> = ordered
            .iter()
            .map(|meeting| {
                let ix = self.view.meetings.iter().position(|one| one.id() == meeting.id()).unwrap_or(0);
                let key = format!("{}|{}", meeting.node, meeting.folder);
                let held_here = meeting.held_by.as_deref() == Some(meeting.node.as_str());
                let place = match meeting.held_by.as_deref() {
                    None => "Reference".to_string(),
                    Some(_) if held_here => "In this node".to_string(),
                    Some(other) => format!("In {other}"),
                };
                let warning = match meeting.state.as_str() {
                    "ok" => String::new(),
                    "missing" => " · not found".to_string(),
                    "ambiguous" => " · several folders".to_string(),
                    other => format!(" · {other}"),
                };
                let mut items: Vec<(String, String)> = Vec::new();
                match meeting.transcripts.as_deref() {
                    Some(files) if files.len() > 1 => {
                        for file in files {
                            let name = file.rsplit('/').next().unwrap_or(file);
                            let side = if name.contains(".microphone.") || name.contains(".mic.") { "Transcript: My Side (microphone)".to_string() } else if name.contains(".system.") { "Transcript: The Others (system)".to_string() } else { format!("Transcript: {name}") };
                            items.push((side, format!("transcript:{file}")));
                        }
                    }
                    _ if meeting.transcript.is_some() => items.push(("Open the Transcript".into(), "open".into())),
                    _ => {}
                }
                if meeting.minutes.is_some() {
                    items.push(("Minutes".into(), "minutes".into()));
                }
                items.push((String::new(), String::new()));
                items.push(("Open in untype studio".into(), "studio".into()));
                items.push(("Show in Finder".into(), "finder".into()));
                items.push(("Open the Folder".into(), "folder".into()));
                items.push((String::new(), String::new()));
                if held_here {
                    items.push(("Move the Recording Back to the Meetings Folder".into(), "move-back".into()));
                } else if meeting.held_by.is_none() && meeting.state == "ok" {
                    items.push(("Move the Recording Into This Node’s Folder…".into(), "move-in".into()));
                }
                // A recording the node holds cannot lose its link while it is there.
                if !held_here {
                    items.push((String::new(), String::new()));
                    items.push(("Remove the Link".into(), "unlink".into()));
                }
                let mut row = Row::new("meeting", ix, key.clone(), meeting.title.clone().unwrap_or_else(|| meeting.folder.clone()));
                let elsewhere = if meeting.node != detail_path { format!(" · {}", meeting.node) } else { String::new() };
                row.facts = format!("{place} · {}{elsewhere}{}{}{}{warning}", meeting.date, meeting.attachments.filter(|count| *count > 0).map(|count| format!(" · 📎{count}")).unwrap_or_default(), meeting.folder_line().map(|folder| format!(" · {folder}")).unwrap_or_default(), meeting.note.as_ref().map(|note| format!(" · {note}")).unwrap_or_default());
                row.menu = items;
                listed.push(key);
                self.row(row, cx)
            })
            .collect();
        *self.lists.listed.borrow_mut() = Arc::new(listed);
        v_flex().child(bar).children(rows).into_any_element()
    }
}
