//! The node's mail menu and the two sheets it leads to: the emails of the node that would move into its mailbox
//! folder (`email gather`: the one command that moves messages, and only the ones ticked here), and the emails of
//! that folder the node does not hold yet (`email collect`: copies, the mailbox is only read).

use crate::forms::Local;
use crate::shell::{NodeDo, Shell, when};
use gpui_kit::component::button::*;
use gpui_kit::component::menu::DropdownMenu as _;
use gpui_kit::component::{ActiveTheme as _, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use worktrail_view::models::*;

/// The mail menu's title: the mailbox folder's name (if any) and when the mail was last updated.
pub(crate) fn menu_title(detail: &NodeDetail) -> String {
    let updated = detail.mail_checked.as_deref().map_or_else(|| "never updated".to_string(), |date| format!("updated {}", when(Some(date))));
    match &detail.mailbox_folder {
        Some(folder) => format!("{} · {updated}", folder.rsplit('/').next().unwrap_or(folder)),
        None => format!("Mail {updated}"),
    }
}

fn listed(title: &str, rows: &[GatherRow]) -> Option<String> {
    (!rows.is_empty()).then(|| format!("{title}:\n{}", rows.iter().map(|row| format!("• {}", row.subject)).collect::<Vec<_>>().join("\n")))
}

impl Shell {
    /// The node's mail menu: its folder in the mailbox, what moves there and what comes from there, and the date
    /// of the last update. While the mailbox is worked on, the two that work on it wait.
    pub(crate) fn mail_menu(&self, detail: &NodeDetail, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = cx.theme();
        let id = SharedString::from(detail.id.clone());
        let folder = detail.mailbox_folder.clone();
        let last = detail.mail_checked.as_deref().map_or_else(|| "Never updated".to_string(), |date| format!("Last: {}", when(Some(date))));
        let busy = self.view.gathering.is_some();
        let title = menu_title(detail);
        h_flex()
            .gap_2()
            .children(self.view.gathering.clone().map(|status| div().id("gathering").test_support().aria_label(status.clone()).text_sm().text_color(theme.muted_foreground).child(status)))
            .child(Button::new("mail-menu").ghost().small().label(title).tooltip("When this node's emails were last updated from the mailbox, and the mailbox folder that gathers them.").dropdown_menu(move |menu, _, _| {
                let ask = |what: &'static str| -> Box<dyn Action> { Box::new(NodeDo { id: id.clone(), what: what.into() }) };
                let menu = menu.label("Mailbox Folder");
                let menu = match &folder {
                    Some(folder) => {
                        let (name, parent) = match folder.rsplit_once('/') {
                            Some((parent, name)) => (name.to_string(), format!("in {parent}")),
                            None => (folder.clone(), "at the top of the mailbox".to_string()),
                        };
                        menu.menu(format!("{name} — {parent}"), ask("mailbox"))
                            .menu("Show in M365Mail", ask("mailbox-show"))
                            .menu_with_disabled("Move the Node’s Emails Here…", ask("gather"), busy)
                            .menu_with_disabled("Save the Folder’s New Emails…", ask("collect"), busy)
                            .menu("Change Folder…", ask("mailbox"))
                    }
                    None => menu.menu("Choose Mailbox Folder…", ask("mailbox")),
                };
                menu.separator().label("Updates From the Mailbox").menu(format!("Mark Mail Updated Now ({last})"), ask("mail-checked"))
            }))
    }

    /// Asks the tool what would move into the node's mailbox folder; the sheet comes when it has answered, or a
    /// note when there is nothing to move.
    pub(crate) fn ask_gather(&mut self) {
        self.later(|model| {
            let plan = model.gather_plan();
            Box::new(move |this, cx| {
                let Some(plan) = plan else { return };
                this.local = Some(if plan.to_move.is_empty() {
                    let message = [listed("In Deleted Items, left there", plan.deleted.as_deref().unwrap_or_default()), listed("No longer in the mailbox", &plan.not_in_mailbox)].into_iter().flatten().collect::<Vec<_>>().join("\n\n");
                    Local::Notice { title: format!("All {} email(s) found are in “{}” already", plan.already_there, plan.folder), message }
                } else {
                    Local::Gather(plan)
                });
                cx.notify();
            })
        });
    }

    /// Asks the tool what the node's mailbox folder holds that the node does not; nothing is saved before the yes.
    pub(crate) fn ask_collect(&mut self) {
        self.later(|model| {
            let plan = model.collect_mail(false);
            Box::new(move |this, cx| {
                let Some(plan) = plan else { return };
                this.local = Some(if plan.to_save.is_empty() {
                    let more = if plan.partial { " The folder holds more than were listed: the oldest were not looked at." } else { "" };
                    Local::Notice { title: format!("Nothing new in “{}”", plan.folder), message: format!("All {} email(s) of the folder are saved in the node already.{more}", plan.in_folder) }
                } else {
                    Local::Collect(plan)
                });
                cx.notify();
            })
        });
    }

    fn mailbox_progress(&self, cx: &mut Context<Self>) -> Option<Div> {
        let theme = cx.theme();
        self.view.gathering.clone().map(|status| div().child(div().id("mailbox-progress").test_support().aria_label(status.clone()).text_sm().text_color(theme.muted_foreground).child(status)))
    }

    /// The gather sheet: its title, its button's words, and what it shows. All that can move are ticked at first.
    pub(crate) fn gather_fields(&self, plan: &GatherAnswer, picked: &[String], cx: &mut Context<Self>) -> (String, String, Div) {
        let theme = cx.theme().clone();
        let all: Vec<String> = plan.to_move.iter().map(|row| row.key.clone()).collect();
        let chosen = all.iter().filter(|key| picked.contains(key)).count();
        let title = format!("Move {chosen} of {} email(s) into “{}”?", all.len(), plan.folder);
        let yes = if chosen == all.len() { "Move All".to_string() } else { format!("Move {chosen}") };
        let ticks = |id: &'static str, label: &'static str, to: Vec<String>, cx: &mut Context<Self>| {
            Button::new(id).ghost().small().label(label).on_click(cx.listener(move |this, _, _, cx| {
                if let Some(form) = &mut this.form {
                    form.picked = to.clone();
                }
                cx.notify();
            }))
        };
        let line = |row: &GatherRow| {
            v_flex()
                .flex_1()
                .min_w_0()
                .child(div().truncate().child(row.subject.clone()))
                .children(row.current_folder.clone().map(|folder| div().text_xs().text_color(theme.muted_foreground).truncate().child(folder)))
        };
        let section = |id: &'static str, title: String| div().id(id).test_support().aria_label(title.clone()).px_2().py_1().bg(theme.muted).text_xs().text_color(theme.muted_foreground).child(title);
        let mut list = v_flex().id("gather-list").max_h(px(380.)).overflow_y_scroll().border_1().border_color(theme.border).rounded_md().child(section("gather-can", format!("Can move ({})", plan.to_move.len())));
        for (ix, row) in plan.to_move.iter().enumerate() {
            let on = picked.contains(&row.key);
            let key = row.key.clone();
            list = list.child(
                h_flex()
                    .id(SharedString::from(format!("gather-row-{ix}")))
                    .test_support()
                    .aria_label(format!("{} · {} · {}", row.subject, row.current_folder.clone().unwrap_or_default(), if on { "ticked" } else { "not ticked" }))
                    .gap_2()
                    .px_2()
                    .py_1()
                    .cursor_pointer()
                    .child(if on { "☑" } else { "☐" })
                    .child(line(row))
                    .child(div().text_xs().text_color(theme.muted_foreground).child(when(row.sent.as_deref())))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if let Some(form) = &mut this.form {
                            match form.picked.iter().position(|one| one == &key) {
                                Some(at) => {
                                    form.picked.remove(at);
                                }
                                None => form.picked.push(key.clone()),
                            }
                        }
                        cx.notify();
                    })),
            );
        }
        // What is listed apart never moves: it cannot be ticked.
        let apart = [("gather-deleted", "In Deleted Items, left there", plan.deleted.clone().unwrap_or_default()), ("gather-gone", "No longer in the mailbox, not moved", plan.not_in_mailbox.clone())];
        for (id, name, rows) in apart {
            if rows.is_empty() {
                continue;
            }
            list = list.child(section(id, format!("{name} ({})", rows.len())));
            for row in &rows {
                list = list.child(h_flex().gap_2().px_2().py_1().text_color(theme.muted_foreground).child("·").child(line(row)).child(div().text_xs().child(when(row.sent.as_deref()))));
            }
        }
        let there = if plan.already_there > 0 { format!(" {} are there already.", plan.already_there) } else { String::new() };
        let fields = v_flex()
            .gap_2()
            .children(self.mailbox_progress(cx))
            .child(div().text_sm().text_color(theme.muted_foreground).child(format!("Newest first, each with the folder it is in now. Only the ticked ones move. M365Mail's Edit ▸ Undo puts them back.{there}")))
            .child(
                h_flex()
                    .gap_1()
                    .child(ticks("gather-all", "Select All", all, cx))
                    .child(ticks("gather-none", "Select None", Vec::new(), cx))
                    .child(div().flex_1())
                    .child(div().id("gather-count").test_support().aria_label(format!("{chosen} selected")).text_xs().text_color(theme.muted_foreground).child(format!("{chosen} selected"))),
            )
            .child(list);
        (title, yes, fields)
    }

    /// The collect sheet: what the mailbox folder holds and the node does not.
    pub(crate) fn collect_fields(&self, plan: &CollectAnswer, cx: &mut Context<Self>) -> (String, String, Div) {
        let theme = cx.theme().clone();
        let title = format!("Save {} email(s) from “{}” into the node?", plan.to_save.len(), plan.folder);
        let mut list = v_flex().id("collect-list").max_h(px(380.)).overflow_y_scroll().border_1().border_color(theme.border).rounded_md();
        for (ix, email) in plan.to_save.iter().enumerate() {
            let from = email.from.as_ref().map(Person::display).unwrap_or_default();
            let mut marks = Vec::new();
            if email.meeting_request {
                marks.push("an invitation");
            }
            if email.has_attachments {
                marks.push("attachments");
            }
            let said = [vec![email.subject.clone(), from.clone()], marks.iter().map(|mark| mark.to_string()).collect()].concat().join(" · ");
            list = list.child(
                h_flex()
                    .id(SharedString::from(format!("collect-row-{ix}")))
                    .test_support()
                    .aria_label(said)
                    .gap_2()
                    .px_2()
                    .py_1()
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w_0()
                            .child(h_flex().gap_2().child(div().truncate().child(email.subject.clone())).when(email.meeting_request, |line| line.child(div().text_xs().text_color(theme.primary).child("invitation"))).when(email.has_attachments, |line| line.child(div().text_xs().child("📎"))))
                            .child(div().text_xs().text_color(theme.muted_foreground).truncate().child(from)),
                    )
                    .child(div().text_xs().text_color(theme.muted_foreground).child(when(email.sent.as_deref()))),
            );
        }
        let more = if plan.partial { " The folder holds more than were listed: the oldest were not looked at." } else { "" };
        let note = format!("These are in the mailbox folder and not in the node. Copies are saved with their attachments; nothing in the mailbox changes. {} of the folder's {} are saved already.{more}", plan.already_saved, plan.in_folder);
        let fields = v_flex().gap_2().children(self.mailbox_progress(cx)).child(div().id("collect-note").test_support().aria_label(note.clone()).text_sm().text_color(theme.muted_foreground).child(note)).child(list);
        (title, "Save".to_string(), fields)
    }
}
