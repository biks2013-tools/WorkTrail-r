//! The Add Emails window, against the stand-in mailbox: a window of its own that belongs to a main window.

use super::*;
use gpui_kit::Modifiers;
use worktrail_gpui::addemail::{self, AddElsewhere, AddEmails};
use worktrail_gpui::keys::Operate;
use worktrail_view::memory::Store as _;
use worktrail_gpui::owned;

/// Opens the window from the Emails tab of the node and gives it.
fn add_window(window: WindowHandle<Root>, shell: &Entity<Shell>, cx: &mut TestAppContext) -> (WindowHandle<Root>, Entity<AddEmails>) {
    step(window, shell, cx, |window, cx| window.click("emails-add", cx));
    cx.run_until_parked();
    let owner = cx.update(|cx| shell.read(cx).model().id.clone());
    cx.update(|cx| addemail::of(&owner, cx)).expect("the Add Emails window is open")
}

fn there(page: WindowHandle<Root>, view: &Entity<AddEmails>, cx: &mut TestAppContext, act: impl FnOnce(&mut gpui_kit::Window, &mut gpui_kit::App)) {
    cx.update_window(page.into(), |_, window, cx| act(window, cx)).unwrap();
    for _ in 0..3 {
        cx.run_until_parked();
        let _ = cx.update_window(page.into(), |_, window, cx| {
            view.update(cx, |view, cx| view.settle(cx));
            window.render_frame(cx);
        });
    }
}

fn gone(owner: &str, cx: &mut TestAppContext) -> bool {
    cx.run_until_parked();
    cx.update(|cx| addemail::of(owner, cx).is_none() && owned::owned(owner, addemail::KIND, cx).is_none())
}

#[gpui_kit::test]
fn emails_are_found_in_the_mailbox_read_and_added_from_a_window_of_their_own(cx: &mut TestAppContext) {
    let bench = Bench::new("add-emails");
    bench.run(&["init"]);
    let node = bench.node("/", "Mail", "project");
    let other = bench.node("/", "Other", "project");
    let (window, shell) = open(&bench, cx);
    settle(window, &shell, cx);
    step(window, &shell, cx, |window, cx| window.click(format!("node-{node}"), cx));
    step(window, &shell, cx, |window, cx| window.click("tab-emails", cx));
    let owner = cx.update(|cx| shell.read(cx).model().id.clone());
    let (page, view) = add_window(window, &shell, cx);
    there(page, &view, cx, |window, cx| {
        assert_eq!(window.find("add-emails").label(), Some("Add Emails to “Mail”"));
        assert_eq!(window.find("found-state").label(), Some("Search your work mailbox"));
        assert_eq!(window.find("peek-state").label(), Some("Select an email"));
        assert_eq!(window.find("add-yes").label(), Some("Add Email"));
        assert_eq!(window.find("add-cancel").label(), Some("Cancel"));
        // Return in the search field searches; it adds nothing.
        window.input("τίποτα τέτοιο", cx);
        window.press("enter", cx);
    });
    there(page, &view, cx, |window, cx| {
        assert_eq!(window.find("found-state").label(), Some("Nothing found"));
        window.press("cmd-a", cx);
        window.input("Προσφορά", cx);
        window.press("enter", cx);
    });
    // The two messages of one conversation, under its header; nothing chosen yet.
    there(page, &view, cx, |window, cx| {
        assert_eq!(window.find("found-thread-0").label(), Some("Προσφορά: φάση 1 · 2"));
        assert_eq!(window.find("found-thread-0-all").label(), Some("Select All"));
        assert!(window.find("found-0").label().is_some_and(|label| label.ends_with("not selected")));
        window.click("found-0", cx);
    });
    // The one chosen is read from the mailbox and shown beside the list.
    let first = cx.update(|cx| view.read(cx).selected().to_vec());
    assert_eq!(first.len(), 1);
    there(page, &view, cx, |window, cx| {
        assert!(window.find("peek-subject").label().is_some_and(|label| label.contains("Προσφορά: φάση 1")));
        assert!(window.find("peek-fields").label().is_some_and(|label| label.starts_with("From ") && label.contains(" · To ") && label.contains(" · Sent ") && label.contains(" · Folder Inbox")));
        assert!(window.try_find("peek-text").is_some() && window.try_find("peek-saved").is_none());
        window.click_with_modifiers("found-1", Modifiers { platform: true, ..Default::default() }, cx);
    });
    there(page, &view, cx, |window, cx| {
        assert_eq!(window.find("add-yes").label(), Some("Add 2 Emails"));
        assert_eq!(window.find("found-thread-0-all").label(), Some("Deselect"));
        window.click("found-thread-0-all", cx);
    });
    there(page, &view, cx, |window, cx| {
        assert_eq!(window.find("add-yes").label(), Some("Add Email"));
        assert_eq!(window.find("peek-state").label(), Some("Select an email"));
        // Nothing chosen: Return adds nothing and the window stays.
        window.press("enter", cx);
    });
    assert!(!gone(&owner, cx));
    // Into another node: the window stays, the row says where it went, and "Cancel" is "Done".
    there(page, &view, cx, |window, cx| window.click("found-0", cx));
    there(page, &view, cx, |window, cx| window.dispatch_action(Box::new(AddElsewhere { node: other.clone().into() }), cx));
    there(page, &view, cx, |window, _| {
        assert!(window.find("found-0").label().is_some_and(|label| label.ends_with("not selected · Saved in Other")), "{:?}", window.find("found-0").label());
        assert_eq!(window.find("add-cancel").label(), Some("Done"));
    });
    assert_eq!(bench.run(&["email", "list", &format!("@{other}")]).as_array().unwrap().len(), 1);
    assert_eq!(bench.run(&["email", "list", &format!("@{node}")]).as_array().unwrap().len(), 0);
    // A command of the menus asked in this window is done by its main window.
    there(page, &view, cx, |window, cx| window.dispatch_action(Box::new(Operate::of(ShortcutAction::Files)), cx));
    settle(window, &shell, cx);
    cx.update(|cx| assert_eq!(shell.read(cx).model().view().tab, DetailTab::Files));
    // Into the window's node, with the whole conversation and a note: one call brings both, and the window closes.
    there(page, &view, cx, |window, cx| window.click("add-thread", cx));
    there(page, &view, cx, |window, cx| {
        assert_eq!(window.find("add-thread").label(), Some("☑ The whole conversation"));
        assert_eq!(window.find("add-attachments").label(), Some("☑ With attachments"));
        window.click("add-attachments", cx);
    });
    there(page, &view, cx, |window, cx| window.click("found-1", cx));
    there(page, &view, cx, |window, cx| window.press("enter", cx));
    assert!(gone(&owner, cx), "the window closes after the emails are added");
    let saved = bench.run(&["email", "list", &format!("@{node}")]);
    assert_eq!(saved.as_array().unwrap().len(), 2, "the whole conversation");
    assert!(saved.as_array().unwrap().iter().all(|email| email["attachments"].as_array().is_none_or(|files| files.iter().all(|file| file["file"].is_null()))), "without attachments: {saved}");
    settle(window, &shell, cx);
    step(window, &shell, cx, |window, cx| window.click("tab-emails", cx));
    cx.update(|cx| assert_eq!(shell.read(cx).model().view().emails.len(), 2, "the main window shows them"));
}

#[gpui_kit::test]
fn the_add_emails_window_is_one_for_its_main_window_and_goes_with_it(cx: &mut TestAppContext) {
    let bench = Bench::new("add-emails-window");
    bench.run(&["init"]);
    let node = bench.node("/", "Mail", "project");
    let other = bench.node("/", "Other", "project");
    bench.run(&["email", "add", &format!("@{other}"), "m1"]);
    let (window, shell) = open(&bench, cx);
    settle(window, &shell, cx);
    step(window, &shell, cx, |window, cx| window.click(format!("node-{node}"), cx));
    let owner = cx.update(|cx| shell.read(cx).model().id.clone());
    // From the Node menu's command, by its hot key's operation.
    step(window, &shell, cx, |window, cx| window.dispatch_action(Box::new(Operate::of(ShortcutAction::AddEmails)), cx));
    cx.run_until_parked();
    let (page, view) = cx.update(|cx| addemail::of(&owner, cx)).expect("opened by the command");
    // Asked again for another node: the same window, on that node.
    step(window, &shell, cx, |window, cx| window.click(format!("node-{other}"), cx));
    step(window, &shell, cx, |window, cx| window.dispatch_action(Box::new(Operate::of(ShortcutAction::AddEmails)), cx));
    cx.run_until_parked();
    let (again, _) = cx.update(|cx| addemail::of(&owner, cx)).unwrap();
    assert_eq!(again, page);
    cx.update(|cx| assert_eq!(view.read(cx).target().id, other));
    // An email the node holds already is left out of what is found; one saved elsewhere says so when it is read.
    there(page, &view, cx, |window, cx| {
        assert_eq!(window.find("add-emails").label(), Some("Add Emails to “Other”"));
        window.input("Προσφορά", cx);
        window.click("add-search-go", cx);
    });
    there(page, &view, cx, |window, _| assert!(window.try_find("found-0").is_some() && window.try_find("found-1").is_none() && window.try_find("found-thread-0").is_none()));
    // Where the window is, is kept under its own name, and it opens there the next time.
    let store = cx.update(|cx| cx.global::<worktrail_gpui::keys::Keys>().store());
    let at = cx.update_window(page.into(), |_, window, cx| {
        owned::keep(owned::ADD_EMAIL, &store, window, cx);
        window.window_bounds().get_bounds()
    }).unwrap();
    assert!(store.text(owned::ADD_EMAIL).is_some());
    cx.update(|cx| assert_eq!(owned::opening(owned::ADD_EMAIL, &store, None, size(px(1040.), px(700.)), cx), at));
    // Escape closes it; it is opened again; and when its main window closes, it closes too.
    there(page, &view, cx, |window, cx| {
        window.click("add-thread", cx);
        window.press("escape", cx);
    });
    assert!(gone(&owner, cx));
    step(window, &shell, cx, |window, cx| window.dispatch_action(Box::new(Operate::of(ShortcutAction::AddEmails)), cx));
    cx.run_until_parked();
    let (page, _) = cx.update(|cx| addemail::of(&owner, cx)).expect("opened again");
    drop(shell);
    cx.update_window(window.into(), |_, window, _| window.remove_window()).unwrap();
    assert!(gone(&owner, cx), "it goes with its main window");
    assert!(cx.update_window(page.into(), |_, _, _| ()).is_err());
}
