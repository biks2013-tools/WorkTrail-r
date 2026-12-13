//! The sheet that cleans disclaimers out of saved emails: the parts the tool found, by disclaimer or by email, each
//! ticked to be removed or kept; nothing is cut before the yes, and the original text can be restored after.

use crate::forms::Local;
use crate::shell::{Shell, when};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::{ActiveTheme as _, Selectable as _, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use worktrail_view::models::*;
use worktrail_view::threads::DisclaimerGroups;

/// What the sheet works on: the emails asked about, and what was found in each (by the email's id).
#[derive(Clone, PartialEq, Debug)]
pub(crate) struct Disclaimers {
    pub emails: Vec<SavedEmail>,
    pub found: Vec<(String, EmailDisclaimers)>,
    /// The node's title, when all its listed emails were asked about.
    pub scope: Option<String>,
}

impl Disclaimers {
    /// Every part found, as the ticks hold it: "<email id>|<part id>".
    pub(crate) fn keys(&self) -> Vec<String> {
        self.found.iter().flat_map(|(email, found)| found.parts.iter().map(move |part| format!("{email}|{}", part.id))).collect()
    }

    /// By disclaimer to begin with, for a node's emails or more than five.
    pub(crate) fn starts_by_email(&self) -> bool {
        !(self.scope.is_some() || self.emails.len() > 5)
    }

    /// The parts to cut of each email, with the hash they were found with: what the tool is asked.
    pub(crate) fn cuts(&self, picked: &[String]) -> Vec<(SavedEmail, String, Vec<String>)> {
        self.found
            .iter()
            .filter_map(|(id, found)| {
                let email = self.emails.iter().find(|email| &email.id() == id)?.clone();
                let parts: Vec<String> = found.parts.iter().filter(|part| picked.contains(&format!("{id}|{}", part.id))).map(|part| part.id.clone()).collect();
                (!parts.is_empty()).then(|| (email, found.hash.clone(), parts))
            })
            .collect()
    }
}

const FOLDED: usize = 4;

impl Shell {
    /// Asks the tool for the disclaimers of the emails; the sheet comes when they are found, a notice when none is.
    pub(crate) fn ask_clean(&mut self, emails: Vec<SavedEmail>, scope: Option<String>) {
        if emails.is_empty() {
            return;
        }
        self.later(move |model| {
            let found = model.find_disclaimers(&emails);
            Box::new(move |this, cx| {
                let found = match found {
                    Ok(found) => found,
                    Err(problem) => return this.model.say(&problem.message),
                };
                // The tool answers in the order of the emails and leaves out one it has no text for; an email saved in
                // two nodes has the same key in both, so each takes the next answer with its key, never the first.
                let mut answers = found.into_iter().peekable();
                let mut found: Vec<(String, EmailDisclaimers)> = Vec::new();
                for email in &emails {
                    if let Some(one) = answers.next_if(|one| one.key == email.key)
                        && !one.parts.is_empty()
                    {
                        found.push((email.id(), one));
                    }
                }
                this.local = Some(if found.is_empty() {
                    Local::Notice { title: "No disclaimers found".to_string(), message: format!("Nothing in the text of the {} email(s) looks like a disclaimer or a notice.", emails.len()) }
                } else {
                    Local::Disclaimers(Disclaimers { emails, found, scope })
                });
                cx.notify();
            })
        });
    }

    /// The sheet's title, its button's words and its body.
    pub(crate) fn clean_fields(&self, plan: &Disclaimers, picked: &[String], opened: &[String], by_email: bool, cx: &mut Context<Self>) -> (String, String, Div) {
        let theme = cx.theme().clone();
        let all = plan.keys();
        let chosen = all.iter().filter(|key| picked.contains(key)).count();
        let title = match (&plan.scope, plan.emails.as_slice()) {
            (Some(scope), _) => format!("Disclaimers in the emails of “{scope}”"),
            (None, [one]) => format!("Disclaimers in “{}”", one.subject),
            (None, many) => format!("Disclaimers in {} emails", many.len()),
        };
        let yes = format!("Remove {chosen} Part{}", if chosen == 1 { "" } else { "s" });
        let set = |id: SharedString, label: String, said: String, to: Vec<String>, cx: &mut Context<Self>| {
            div().id(id).test_support().aria_label(said).cursor_pointer().child(label).on_click(cx.listener(move |this, _, _, cx| {
                if let Some(form) = &mut this.form {
                    form.picked = to.clone();
                }
                cx.notify();
            }))
        };
        let with = |keys: &[String], on: bool| -> Vec<String> {
            let mut next: Vec<String> = picked.iter().filter(|key| !keys.contains(key)).cloned().collect();
            if on {
                next.extend(keys.iter().cloned());
            }
            next
        };
        let open = |id: SharedString, label: String, key: String, cx: &mut Context<Self>| {
            Button::new(id).ghost().small().label(label).on_click(cx.listener(move |this, _, _, cx| {
                if let Some(form) = &mut this.form {
                    match form.opened.iter().position(|one| one == &key) {
                        Some(at) => {
                            form.opened.remove(at);
                        }
                        None => form.opened.push(key.clone()),
                    }
                }
                cx.notify();
            }))
        };
        let subject_of = |id: &str| plan.emails.iter().find(|email| email.id() == id).map(|email| format!("{} · {} · {}", email.subject, email.from.as_ref().map(Person::display).unwrap_or_default(), when(email.sent.as_deref()))).unwrap_or_default();
        let mut list = v_flex().id("clean-list").max_h(px(420.)).overflow_y_scroll().border_1().border_color(theme.border).rounded_md();
        if by_email {
            for (e, (id, found)) in plan.found.iter().enumerate() {
                let full = opened.contains(&format!("email:{id}"));
                list = list.child(div().id(SharedString::from(format!("clean-email-{e}"))).test_support().aria_label(subject_of(id)).px_2().py_1().bg(theme.muted).text_xs().child(subject_of(id)));
                let mut line = found.start.max(0) as usize;
                for (p, part) in found.parts.iter().enumerate() {
                    // The text between the parts: folded to its number of lines unless it is asked in full.
                    let (from, to) = (part.from.max(0) as usize, part.to.max(0) as usize);
                    if from > line {
                        list = list.child(if full { div().px_2().text_xs().text_color(theme.muted_foreground).child(found.lines[line.min(found.lines.len())..from.min(found.lines.len())].join("\n")) } else { div().px_2().text_xs().text_color(theme.muted_foreground).child(format!("⋯ {} more lines", from - line)) });
                    }
                    line = to + 1;
                    let key = format!("{id}|{}", part.id);
                    let on = picked.contains(&key);
                    list = list.child(
                        h_flex()
                            .items_start()
                            .gap_2()
                            .px_2()
                            .py_1()
                            .child(set(format!("clean-part-{e}-{p}").into(), if on { "☑ Remove" } else { "☐ Keep" }.to_string(), if on { "Remove" } else { "Keep" }.to_string(), with(std::slice::from_ref(&key), !on), cx))
                            .child(div().flex_1().min_w_0().text_sm().bg(theme.warning.opacity(0.18)).child(part.text.clone())),
                    );
                }
                if found.lines.len() > line {
                    list = list.child(div().px_2().text_xs().text_color(theme.muted_foreground).child(if full { found.lines[line..].join("\n") } else { format!("⋯ {} more lines", found.lines.len() - line) }));
                }
                list = list.child(h_flex().px_2().child(open(format!("clean-full-{e}").into(), if full { "Show folded" } else { "Show in full" }.to_string(), format!("email:{id}"), cx)));
            }
        } else {
            for (g, group) in DisclaimerGroups::group(&plan.found).iter().enumerate() {
                let keys: Vec<String> = group.occurrences.iter().map(|occurrence| occurrence.key()).collect();
                let on = keys.iter().filter(|key| picked.contains(key)).count();
                let (mark, state) = if on == keys.len() { ("☑", "all") } else if on == 0 { ("☐", "none") } else { ("◪", "some") };
                let lines: Vec<&str> = group.text.lines().collect();
                let (all_lines, its_emails) = (opened.contains(&format!("lines:{}", group.id)), opened.contains(&format!("emails:{}", group.id)));
                let shown = if all_lines || lines.len() <= FOLDED { group.text.clone() } else { lines[..FOLDED].join("\n") };
                let mut block = v_flex().px_2().py_1().gap_1().border_b_1().border_color(theme.border).child(
                    h_flex()
                        .items_start()
                        .gap_2()
                        .child(set(format!("clean-group-{g}").into(), mark.to_string(), format!("{} email(s) · {state}", group.emails()), with(&keys, on != keys.len()), cx))
                        .child(v_flex().flex_1().min_w_0().child(div().text_xs().text_color(theme.muted_foreground).child(format!("In {} email(s) · {}", group.emails(), group.reasons.join(", ")))).child(div().text_sm().child(shown))),
                );
                let mut more = h_flex().gap_1();
                if lines.len() > FOLDED {
                    more = more.child(open(format!("clean-lines-{g}").into(), if all_lines { "Show less".to_string() } else { format!("Show all {} lines", lines.len()) }, format!("lines:{}", group.id), cx));
                }
                more = more.child(open(format!("clean-emails-{g}").into(), if its_emails { "Hide its emails".to_string() } else { format!("Show its {} emails", group.emails()) }, format!("emails:{}", group.id), cx));
                block = block.child(more);
                if its_emails {
                    for (o, occurrence) in group.occurrences.iter().enumerate() {
                        let key = occurrence.key();
                        let on = picked.contains(&key);
                        block = block.child(h_flex().pl_6().gap_2().child(set(format!("clean-occurrence-{g}-{o}").into(), if on { "☑" } else { "☐" }.to_string(), if on { "Remove" } else { "Keep" }.to_string(), with(std::slice::from_ref(&key), !on), cx)).child(div().flex_1().min_w_0().truncate().text_xs().child(subject_of(&occurrence.email))));
                    }
                }
                list = list.child(block);
            }
        }
        let ticks = |id: &'static str, label: &'static str, to: Vec<String>, cx: &mut Context<Self>| {
            Button::new(id).ghost().small().label(label).on_click(cx.listener(move |this, _, _, cx| {
                if let Some(form) = &mut this.form {
                    form.picked = to.clone();
                }
                cx.notify();
            }))
        };
        let view = |id: &'static str, label: &'static str, to: bool, cx: &mut Context<Self>| {
            Button::new(id).ghost().small().selected(by_email == to).label(label).on_click(cx.listener(move |this, _, _, cx| {
                if let Some(form) = &mut this.form {
                    form.by_email = to;
                }
                cx.notify();
            }))
        };
        let emails = plan.found.iter().filter(|(id, found)| found.parts.iter().any(|part| picked.contains(&format!("{id}|{}", part.id)))).count();
        let count = format!("{chosen} of {} parts in {emails} emails", all.len());
        let body = v_flex()
            .gap_2()
            .child(div().text_sm().text_color(theme.muted_foreground).child("What is ticked is cut out of the saved text. The original stays beside it, and “Restore Original Text” brings it back."))
            .when(plan.emails.len() > 1, |body| body.child(h_flex().gap_1().child(view("clean-by-disclaimer", "By Disclaimer", false, cx)).child(view("clean-by-email", "By Email", true, cx))))
            .child(list)
            .child(h_flex().gap_1().child(ticks("clean-all", "Select All", all.clone(), cx)).child(ticks("clean-none", "Select None", Vec::new(), cx)).child(div().flex_1()).child(div().id("clean-count").test_support().aria_label(count.clone()).text_xs().text_color(theme.muted_foreground).child(count)));
        (title, yes, body)
    }
}
