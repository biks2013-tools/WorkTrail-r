//! The Emails, Attachments and Meetings tabs: folders of the user's, conversations, several rows chosen, the order.

use super::*;
use gpui_kit::Modifiers;

fn go(window: WindowHandle<Root>, shell: &Entity<Shell>, cx: &mut TestAppContext, act: impl FnOnce(&mut gpui_kit::Window, &mut gpui_kit::App)) {
    cx.update_window(window.into(), |_, window, cx| act(window, cx)).unwrap();
    for _ in 0..3 {
        cx.run_until_parked();
        settle(window, shell, cx);
    }
}

fn do_row(list: &'static str, key: &str, what: &str) -> Box<dyn gpui_kit::Action> {
    Box::new(RowDo { row: list.into(), key: key.to_string().into(), what: what.to_string().into() })
}

fn type_name(window: WindowHandle<Root>, shell: &Entity<Shell>, cx: &mut TestAppContext, title: &str, name: &str) {
    let title = title.to_string();
    let name = name.to_string();
    go(window, shell, cx, move |window, cx| {
        assert_eq!(window.find("form-title").label(), Some(title.as_str()));
        window.input(&name, cx);
        window.press("enter", cx);
    });
}

#[gpui_kit::test]
fn emails_are_read_by_conversation_filed_in_folders_and_hidden(cx: &mut TestAppContext) {
    let bench = Bench::new("emails-tab");
    bench.run(&["init"]);
    let node = bench.node("/", "Mail", "project");
    bench.run(&["email", "add", &format!("@{node}"), "m1"]);
    bench.run(&["email", "add", &format!("@{node}"), "m2"]);
    let (window, shell) = open(&bench, cx);
    settle(window, &shell, cx);
    go(window, &shell, cx, |window, cx| window.click(format!("node-{node}"), cx));
    go(window, &shell, cx, |window, cx| window.click("tab-emails", cx));
    let emails = |cx: &mut TestAppContext| cx.update(|cx| shell.read(cx).model().view().emails.clone());
    let folders = |cx: &mut TestAppContext| cx.update(|cx| shell.read(cx).model().view().mail_folders.iter().map(|folder| folder.name.clone()).collect::<Vec<_>>());
    let filed = |cx: &mut TestAppContext| emails(cx).iter().map(|email| email.mail_folder.clone().unwrap_or_default()).collect::<Vec<_>>();
    let selection = |cx: &mut TestAppContext| cx.update(|cx| shell.read(cx).model().view().mail_selection.clone().map(|selection| (selection.kind, selection.messages.len())));
    // The two messages are one conversation, closed: chosen as a whole, its messages are listed beside it.
    let conversation = cx.update(|cx| shell.read(cx).listed())[0].clone();
    assert!(conversation.starts_with("c||"), "{conversation}");
    go(window, &shell, cx, |window, cx| {
        assert_eq!(window.find("pane-said").label(), Some("Select an email"));
        assert_eq!(window.find("conversation-0").label(), Some("Προσφορά: φάση 1 · 2 messages · closed"));
        assert!(window.try_find("email-0").is_none());
        window.click("conversation-0", cx);
    });
    go(window, &shell, cx, |window, cx| {
        assert_eq!(window.find("conversation-title").label(), Some("Προσφορά: φάση 1 · 2 messages"));
        assert!(window.try_find(("conversation-message", 1usize)).is_some());
        window.click("conversation-0-toggle", cx);
    });
    assert_eq!(selection(cx), Some(("conversation".to_string(), 2)));
    // Open: its messages are rows, the newest first until the order is turned; one chosen is read with its card.
    let newest = emails(cx).iter().enumerate().max_by_key(|(_, email)| email.sent.clone()).map(|(ix, _)| ix).unwrap();
    let (new_row, old_row) = (format!("email-{newest}"), format!("email-{}", 1 - newest));
    go(window, &shell, cx, |window, cx| {
        assert!(window.find(new_row.clone()).bounds().origin.y < window.find(old_row.clone()).bounds().origin.y);
        assert_eq!(window.find("emails-order").label(), Some("Newest First"));
        window.click("emails-order", cx);
    });
    go(window, &shell, cx, |window, cx| {
        assert!(window.find(new_row.clone()).bounds().origin.y > window.find(old_row.clone()).bounds().origin.y);
        assert_eq!(window.find("emails-order").label(), Some("Oldest First"));
        window.click(new_row.clone(), cx);
    });
    go(window, &shell, cx, |window, cx| {
        assert!(window.try_find("email-card").is_some());
        // Collapse All: what was chosen inside is the conversation now.
        window.click("emails-collapse", cx);
    });
    assert_eq!(selection(cx), Some(("conversation".to_string(), 2)));
    go(window, &shell, cx, |window, cx| {
        assert!(window.try_find("conversation-title").is_some() && window.try_find(new_row.clone()).is_none());
        window.click("emails-expand", cx);
    });
    go(window, &shell, cx, |window, cx| {
        assert!(window.try_find(new_row.clone()).is_some());
        window.click("emails-new-folder", cx);
    });
    // A folder: made, with a name; one with "/" or a taken name is refused and the form stays.
    type_name(window, &shell, cx, "New Folder", "Προσφορές");
    assert_eq!(folders(cx), ["Προσφορές"]);
    // A name with "/" cannot be given at all: "Create" is off and Return does nothing (the Swift app's rule).
    go(window, &shell, cx, |window, cx| window.click("emails-new-folder", cx));
    go(window, &shell, cx, |window, cx| {
        window.input("α/β", cx);
        window.press("enter", cx);
    });
    go(window, &shell, cx, |window, cx| {
        assert!(window.try_find("form-title").is_some());
        assert_eq!(shell.read(cx).model().view().error_message, None);
        window.press("escape", cx);
    });
    {
        let (name, said) = ("προσφορές", "There is a folder “προσφορές” already.");
        go(window, &shell, cx, |window, cx| window.click("emails-new-folder", cx));
        let message = refused(window, &shell, cx, |window, cx| {
            window.input(name, cx);
            window.press("enter", cx);
        });
        assert_eq!(message, said);
        cx.update(|cx| shell.read(cx).model().dismiss_error());
        go(window, &shell, cx, |window, cx| {
            assert!(window.try_find("form-title").is_some());
            window.press("escape", cx);
        });
    }
    // The whole conversation into the folder, from its menu; one message out again; back by dragging its row.
    go(window, &shell, cx, |window, cx| {
        assert_eq!(window.find("mailfolder-0").label(), Some("Προσφορές · 0 · closed"));
        window.dispatch_action(do_row("conversation", &conversation, "move:Προσφορές"), cx);
    });
    assert_eq!(filed(cx), ["Προσφορές", "Προσφορές"]);
    go(window, &shell, cx, |window, cx| {
        assert_eq!(window.find("mailfolder-0").label(), Some("Προσφορές · 2 · closed"));
        assert!(window.try_find("conversation-0").is_none());
        window.click("mailfolder-0", cx);
    });
    let one = emails(cx)[0].id();
    go(window, &shell, cx, |window, cx| {
        assert_eq!(window.find("mailfolder-0").label(), Some("Προσφορές · 2 · open"));
        window.dispatch_action(do_row("email", &one, "move:"), cx);
    });
    assert_eq!(filed(cx).iter().filter(|name| name.is_empty()).count(), 1);
    go(window, &shell, cx, |window, cx| window.drag_to("email-0", "mailfolder-0", cx));
    assert_eq!(filed(cx), ["Προσφορές", "Προσφορές"]);
    // "Move to a New Folder…" makes the folder and files the message in it; the folder is renamed, then removed.
    go(window, &shell, cx, |window, cx| window.dispatch_action(do_row("email", &one, "move-new"), cx));
    go(window, &shell, cx, |window, _| assert_eq!(window.find("form-yes").label(), Some("Create and Move")));
    type_name(window, &shell, cx, "New Folder", "Δεύτερος");
    assert_eq!(filed(cx).iter().filter(|name| *name == "Δεύτερος").count(), 1);
    go(window, &shell, cx, |window, cx| window.dispatch_action(do_row("mailfolder", "Δεύτερος", "rename"), cx));
    go(window, &shell, cx, |window, _| assert_eq!(window.find("form-text").value(), Some("Δεύτερος")));
    type_name(window, &shell, cx, "Rename “Δεύτερος”", "Άλλος");
    assert!(folders(cx).contains(&"Άλλος".to_string()) && !folders(cx).contains(&"Δεύτερος".to_string()));
    go(window, &shell, cx, |window, cx| window.dispatch_action(do_row("mailfolder", "Άλλος", "remove"), cx));
    go(window, &shell, cx, |window, cx| {
        assert_eq!(window.find("form-title").label(), Some("Remove the Folder “Άλλος”?"));
        window.press("enter", cx);
    });
    assert_eq!(folders(cx), ["Προσφορές"]);
    assert_eq!(emails(cx).len(), 2, "removing a folder removes no email");
    // Hidden: an email leaves the list; only the hidden; all shown again.
    go(window, &shell, cx, |window, cx| window.dispatch_action(do_row("email", &one, "hide"), cx));
    go(window, &shell, cx, |window, cx| {
        assert!(window.try_find("email-0").is_none());
        window.dispatch_action(do_row("bar", "", "only-hidden"), cx);
    });
    cx.update(|cx| assert_eq!(shell.read(cx).listed(), std::slice::from_ref(&one)));
    go(window, &shell, cx, |window, cx| window.dispatch_action(do_row("bar", "", "only-hidden"), cx));
    go(window, &shell, cx, |window, cx| window.dispatch_action(do_row("bar", "", "show-all"), cx));
    assert!(emails(cx).iter().all(|email| !email.is_hidden()));
}

#[gpui_kit::test]
fn attachments_are_sorted_chosen_together_filed_and_put_in_history(cx: &mut TestAppContext) {
    let bench = Bench::new("attachments-tab");
    bench.run(&["init"]);
    let node = bench.node("/", "Mail", "project");
    bench.run(&["email", "add", &format!("@{node}"), "m1"]);
    bench.run(&["email", "folder", "add", &format!("@{node}"), "Τελικά"]);
    let (window, shell) = open(&bench, cx);
    settle(window, &shell, cx);
    go(window, &shell, cx, |window, cx| window.click(format!("node-{node}"), cx));
    go(window, &shell, cx, |window, cx| window.click("tab-attachments", cx));
    let attachments = |cx: &mut TestAppContext| cx.update(|cx| shell.read(cx).model().view().attachments.clone());
    let all = attachments(cx);
    assert_eq!(all.len(), 2);
    let (small, large) = if all[0].size <= all[1].size { (0, 1) } else { (1, 0) };
    let (small_row, large_row) = (format!("attachment-{small}"), format!("attachment-{large}"));
    // A click on a column sorts by it; again turns the order round.
    go(window, &shell, cx, |window, cx| window.click("attachments-by-size", cx));
    go(window, &shell, cx, |window, cx| {
        assert_eq!(window.find("attachments-by-size").label(), Some("Size ↑"));
        assert!(window.find(small_row.clone()).bounds().origin.y < window.find(large_row.clone()).bounds().origin.y);
        window.click("attachments-by-size", cx);
    });
    go(window, &shell, cx, |window, cx| {
        assert_eq!(window.find("attachments-by-size").label(), Some("Size ↓"));
        assert!(window.find(small_row.clone()).bounds().origin.y > window.find(large_row.clone()).bounds().origin.y);
        window.click(small_row.clone(), cx);
    });
    // Two chosen: the menu of one of them marks both, files both, and puts both in History.
    go(window, &shell, cx, |window, cx| window.click_with_modifiers(large_row.clone(), Modifiers { platform: true, ..Default::default() }, cx));
    let first = all[0].file.clone();
    go(window, &shell, cx, |window, cx| window.dispatch_action(do_row("attachment", &first, "mark"), cx));
    assert!(attachments(cx).iter().all(SavedAttachment::is_document));
    go(window, &shell, cx, |window, cx| window.dispatch_action(do_row("attachment", &first, "move:Τελικά"), cx));
    assert!(attachments(cx).iter().all(|attachment| attachment.folder_name() == "Τελικά"));
    go(window, &shell, cx, |window, cx| {
        assert_eq!(window.find("mailfolder-0").label(), Some("Τελικά · 2 · closed"));
        assert!(window.try_find(small_row.clone()).is_none());
        window.click("mailfolder-0", cx);
    });
    go(window, &shell, cx, |window, cx| {
        assert!(window.try_find(small_row.clone()).is_some());
        window.dispatch_action(do_row("attachment", &first, "move-with-email"), cx);
    });
    assert!(attachments(cx).iter().all(|attachment| attachment.folder_name().is_empty()));
    // One that is not among the chosen, dragged onto the folder, goes alone.
    go(window, &shell, cx, |window, cx| window.click(large_row.clone(), cx));
    go(window, &shell, cx, |window, cx| window.drag_to(small_row.clone(), "mailfolder-0", cx));
    assert_eq!(attachments(cx).iter().filter(|attachment| attachment.folder_name() == "Τελικά").count(), 1);
    go(window, &shell, cx, |window, cx| window.click(small_row.clone(), cx));
    go(window, &shell, cx, |window, cx| window.click_with_modifiers(large_row.clone(), Modifiers { platform: true, ..Default::default() }, cx));
    go(window, &shell, cx, |window, cx| window.dispatch_action(do_row("attachment", &first, "history"), cx));
    assert!(attachments(cx).iter().all(SavedAttachment::is_archived));
    go(window, &shell, cx, |window, cx| {
        assert_eq!(window.find("attachments-history").label(), Some("History (2)"));
        assert!(window.try_find(small_row.clone()).is_none());
        window.click("attachments-history", cx);
    });
    go(window, &shell, cx, |window, cx| {
        assert!(window.try_find(small_row.clone()).is_some());
        window.dispatch_action(do_row("attachments-history", "history", "back-all"), cx);
    });
    assert!(attachments(cx).iter().all(|attachment| !attachment.is_archived()));
    // ⌫ on the chosen ones asks before the trash; Escape keeps them. "Show Email" goes to the email.
    go(window, &shell, cx, |window, cx| window.click(large_row.clone(), cx));
    go(window, &shell, cx, |window, cx| window.press("backspace", cx));
    go(window, &shell, cx, |window, cx| {
        assert!(window.try_find("confirmation-title").is_some());
        window.press("escape", cx);
    });
    assert_eq!(attachments(cx).len(), 2);
    go(window, &shell, cx, |window, cx| window.dispatch_action(do_row("attachment", &first, "show-email"), cx));
    go(window, &shell, cx, |window, _| {
        assert!(window.try_find("email-card").is_some());
        assert_eq!(window.find("shown-title").label(), Some("Προσφορά: φάση 1"));
    });
    // And from Documents, an attachment that is a document is found among the attachments, its folder open.
    go(window, &shell, cx, |window, cx| window.click("tab-attachments", cx));
    let filed = attachments(cx).into_iter().find(|attachment| attachment.folder_name() == "Τελικά").unwrap();
    go(window, &shell, cx, |window, cx| window.click("mailfolder-0", cx));
    go(window, &shell, cx, |window, cx| window.click("tab-documents", cx));
    go(window, &shell, cx, |window, cx| window.dispatch_action(do_row("document", &filed.file, "source"), cx));
    cx.update(|cx| {
        assert_eq!(shell.read(cx).model().view().tab, DetailTab::Attachments);
        assert_eq!(shell.read(cx).chosen(), std::slice::from_ref(&filed.file));
        assert!(shell.read(cx).listed().contains(&filed.file));
    });
}

#[gpui_kit::test]
fn a_recording_is_moved_into_the_node_after_a_question_and_back(cx: &mut TestAppContext) {
    let bench = Bench::new("meetings-tab");
    bench.run(&["init"]);
    let node = bench.node("/", "Case", "project");
    let (old, new) = ("recording-2026-11-10-10-00", "recording-2026-11-12-09-30");
    recording(&bench, old);
    recording(&bench, new);
    bench.run(&["meeting", "link", &format!("@{node}"), old]);
    bench.run(&["meeting", "link", &format!("@{node}"), new]);
    let (window, shell) = open(&bench, cx);
    settle(window, &shell, cx);
    go(window, &shell, cx, |window, cx| window.click(format!("node-{node}"), cx));
    go(window, &shell, cx, |window, cx| window.click("tab-meetings", cx));
    let meetings = |cx: &mut TestAppContext| cx.update(|cx| shell.read(cx).model().view().meetings.clone());
    let key = |folder: &str, cx: &mut TestAppContext| meetings(cx).iter().find(|meeting| meeting.folder == folder).map(|meeting| format!("{}|{}", meeting.node, meeting.folder)).unwrap();
    let (old_key, new_key) = (key(old, cx), key(new, cx));
    // The newest first, until the order is turned; it is kept.
    cx.update(|cx| assert_eq!(shell.read(cx).listed(), [new_key.clone(), old_key.clone()]));
    go(window, &shell, cx, |window, cx| {
        assert_eq!(window.find("meetings-order").label(), Some("Newest First"));
        window.click("meetings-order", cx);
    });
    cx.update(|cx| assert_eq!(shell.read(cx).listed(), [old_key.clone(), new_key.clone()]));
    // Into the node's folder: asked first; Escape leaves it, Return moves it; then back.
    let held = |cx: &mut TestAppContext| meetings(cx).iter().find(|meeting| meeting.folder == old).and_then(|meeting| meeting.held_by.clone());
    for (answer, moved) in [("escape", false), ("enter", true)] {
        go(window, &shell, cx, |window, cx| window.dispatch_action(do_row("meeting", &old_key, "move-in"), cx));
        go(window, &shell, cx, |window, cx| {
            assert_eq!(window.find("confirmation-title").label(), Some("Move the recording into this node’s folder?"));
            window.press(answer, cx);
        });
        assert_eq!(held(cx).is_some(), moved, "{answer}");
    }
    assert!(!bench.base.join("meetings").join(old).exists());
    let old_key = meetings(cx).iter().find(|meeting| meeting.held_by.is_some()).map(|meeting| format!("{}|{}", meeting.node, meeting.folder)).unwrap();
    go(window, &shell, cx, |window, cx| window.dispatch_action(do_row("meeting", &old_key, "move-back"), cx));
    assert_eq!(held(cx), None);
    assert!(bench.base.join("meetings").join(old).exists());
}

#[gpui_kit::test]
fn disclaimers_are_cut_out_of_saved_emails_only_where_ticked_and_put_back(cx: &mut TestAppContext) {
    let bench = Bench::new("clean-sheet");
    bench.run(&["init"]);
    let node = bench.node("/", "Mail", "project");
    bench.run(&["email", "add", &format!("@{node}"), "m1"]);
    bench.run(&["email", "add", &format!("@{node}"), "m2"]);
    let folder = PathBuf::from(bench.run(&["node", "show", &format!("@{node}")])["folder"].as_str().unwrap());
    let bodies = || {
        let mut all: Vec<PathBuf> = std::fs::read_dir(folder.join("_emails")).unwrap().map(|entry| entry.unwrap().path().join("body.md")).filter(|path| path.exists()).collect();
        all.sort();
        all
    };
    let warned = || bodies().iter().filter(|path| std::fs::read_to_string(path).unwrap().contains("CAUTION")).count();
    let (window, shell) = open(&bench, cx);
    settle(window, &shell, cx);
    go(window, &shell, cx, |window, cx| window.click(format!("node-{node}"), cx));
    go(window, &shell, cx, |window, cx| window.click("tab-emails", cx));
    // Nothing that looks like a disclaimer: said, and no sheet to tick.
    go(window, &shell, cx, |window, cx| window.click("emails-clean", cx));
    go(window, &shell, cx, |window, cx| {
        assert_eq!(window.find("form-title").label(), Some("No disclaimers found"));
        window.press("enter", cx);
    });
    for path in bodies() {
        std::fs::write(&path, "# Subject\n\n- From: A\n\n---\n\nCAUTION: This is an external email. Do not click links.\n\nHello there,\nplease see the offer.\n").unwrap();
    }
    assert_eq!(warned(), 2);
    // All the node's emails: by disclaimer, one group found in both, everything ticked.
    go(window, &shell, cx, |window, cx| window.click("emails-clean", cx));
    go(window, &shell, cx, |window, cx| {
        assert_eq!(window.find("form-title").label(), Some("Disclaimers in the emails of “Mail”"));
        assert_eq!(window.find("clean-group-0").label(), Some("2 email(s) · all"));
        assert_eq!(window.find("clean-count").label(), Some("2 of 2 parts in 2 emails"));
        assert_eq!(window.find("form-yes").label(), Some("Remove 2 Parts"));
        window.click("clean-group-0", cx);
    });
    // Nothing ticked: Return removes nothing and the sheet stays.
    go(window, &shell, cx, |window, cx| {
        assert_eq!(window.find("clean-group-0").label(), Some("2 email(s) · none"));
        assert_eq!(window.find("form-yes").label(), Some("Remove 0 Parts"));
        window.press("enter", cx);
    });
    go(window, &shell, cx, |window, cx| {
        assert!(window.try_find("form-title").is_some());
        window.click("clean-all", cx);
    });
    go(window, &shell, cx, |window, cx| window.click("clean-emails-0", cx));
    go(window, &shell, cx, |window, cx| {
        assert_eq!(window.find("clean-occurrence-0-1").label(), Some("Remove"));
        window.click("clean-by-email", cx);
    });
    // By email: one part kept; only the other email is cut.
    go(window, &shell, cx, |window, cx| {
        assert_eq!(window.find("clean-part-0-0").label(), Some("Remove"));
        window.click("clean-part-0-0", cx);
    });
    go(window, &shell, cx, |window, cx| {
        assert_eq!(window.find("clean-part-0-0").label(), Some("Keep"));
        assert_eq!(window.find("clean-count").label(), Some("1 of 2 parts in 1 emails"));
        assert_eq!(window.find("form-yes").label(), Some("Remove 1 Part"));
        // Escape leaves everything as it was.
        window.press("escape", cx);
    });
    assert_eq!(warned(), 2);
    go(window, &shell, cx, |window, cx| window.click("emails-clean", cx));
    go(window, &shell, cx, |window, cx| window.click("clean-by-email", cx));
    go(window, &shell, cx, |window, cx| window.click("clean-part-0-0", cx));
    go(window, &shell, cx, |window, cx| window.press("enter", cx));
    go(window, &shell, cx, |window, _| assert!(window.try_find("form-title").is_none()));
    assert_eq!(warned(), 1);
    // The original text comes back.
    let cleaned = cx.update(|cx| shell.read(cx).model().view().emails.clone()).into_iter().find(|email| email.cleaned.is_some()).expect("one email says it was cleaned");
    go(window, &shell, cx, |window, cx| window.dispatch_action(do_row("email", &cleaned.id(), "restore"), cx));
    assert_eq!(warned(), 2);
    // A longer notice: folded to four lines until asked; the text around a part folded until "Show in full";
    // "Select None" lets every part go.
    for path in bodies() {
        std::fs::write(&path, "# Subject\n\n- From: A\n\n---\n\nHello there,\nplease see the offer.\nSecond line.\n\nCONFIDENTIALITY NOTICE: This email and any attachments are confidential.\nIf you are not the intended recipient, please notify the sender.\nAny use, copying or distribution is prohibited.\nThe sender accepts no liability.\nThis message was checked for viruses.\n").unwrap();
    }
    go(window, &shell, cx, |window, cx| window.click("emails-clean", cx));
    go(window, &shell, cx, |window, cx| {
        let label = window.find("clean-lines-0").label().unwrap_or_default().to_string();
        assert!(label.starts_with("Show all"), "{label}");
        window.click("clean-lines-0", cx);
    });
    go(window, &shell, cx, |window, cx| {
        assert_eq!(window.find("clean-lines-0").label(), Some("Show less"));
        window.click("clean-none", cx);
    });
    go(window, &shell, cx, |window, cx| {
        assert!(window.find("clean-count").label().is_some_and(|said| said.starts_with("0 of ")));
        window.click("clean-by-email", cx);
    });
    go(window, &shell, cx, |window, cx| {
        assert_eq!(window.find("clean-full-0").label(), Some("Show in full"));
        window.click("clean-full-0", cx);
    });
    go(window, &shell, cx, |window, cx| {
        assert_eq!(window.find("clean-full-0").label(), Some("Show folded"));
        window.press("escape", cx);
    });
}
