//! The node's mail menu: what moves into its mailbox folder, what is saved from it, and the header that holds it.

use super::*;

fn chosen(bench: &Bench, cx: &mut TestAppContext, title: &str) -> (WindowHandle<Root>, Entity<Shell>, String) {
    bench.run(&["init"]);
    let node = bench.node("/", title, "project");
    let (window, shell) = open(bench, cx);
    settle(window, &shell, cx);
    step(window, &shell, cx, |window, cx| window.click(format!("node-{node}"), cx));
    (window, shell, node)
}

fn log(bench: &Bench) -> String {
    std::fs::read_to_string(bench.base.join("mail/calls.log")).unwrap_or_default()
}

#[gpui_kit::test]
fn the_emails_of_a_node_move_into_its_mailbox_folder_only_the_ticked_ones(cx: &mut TestAppContext) {
    let bench = Bench::new("gather");
    let (window, shell, node) = chosen(&bench, cx, "Case");
    let at = format!("@{node}");
    bench.run(&["email", "add", &at, "m1"]);
    bench.run(&["email", "add", &at, "m2"]);
    bench.run(&["email", "inbox", &at, "--set", "Inbox/Project X"]);
    let go = |cx: &mut TestAppContext| {
        cx.run_until_parked();
        settle(window, &shell, cx);
    };
    step(window, &shell, cx, |window, cx| window.dispatch_action(ask_node(&node, "gather"), cx));
    go(cx);
    let mut first = String::new();
    step(window, &shell, cx, |window, cx| {
        assert_eq!(window.find("form-title").label(), Some("Move 2 of 2 email(s) into “Inbox/Project X”?"));
        assert_eq!(window.find("form-yes").label(), Some("Move All"));
        assert_eq!(window.find("gather-can").label(), Some("Can move (2)"));
        first = window.find("gather-row-0").label().unwrap_or_default().to_string();
        assert!(first.ends_with(" · ticked"), "{first}");
        window.click("gather-none", cx);
    });
    step(window, &shell, cx, |window, cx| {
        assert_eq!(window.find("gather-count").label(), Some("0 selected"));
        // Nothing ticked: Return moves nothing and the sheet stays.
        window.press("enter", cx);
    });
    go(cx);
    assert!(!log(&bench).contains("moved "));
    step(window, &shell, cx, |window, cx| {
        assert!(window.try_find("form-title").is_some());
        window.click("gather-all", cx);
    });
    step(window, &shell, cx, |window, cx| window.click("gather-row-0", cx));
    step(window, &shell, cx, |window, cx| {
        assert_eq!(window.find("form-title").label(), Some("Move 1 of 2 email(s) into “Inbox/Project X”?"));
        assert_eq!(window.find("form-yes").label(), Some("Move 1"));
        window.press("enter", cx);
    });
    go(cx);
    step(window, &shell, cx, |window, _| assert!(window.try_find("form-title").is_none()));
    // The one left unticked stayed where it was.
    let moved: Vec<String> = log(&bench).lines().filter(|line| line.starts_with("moved ")).map(str::to_string).collect();
    assert_eq!(moved.len(), 1, "{moved:?}");
    let other = if first.starts_with("RE:") { "moved m1 f-x" } else { "moved m2 f-x" };
    assert_eq!(moved[0], other);
    // Asked again, it is the one that can still move; Escape leaves it.
    step(window, &shell, cx, |window, cx| window.dispatch_action(ask_node(&node, "gather"), cx));
    go(cx);
    step(window, &shell, cx, |window, cx| {
        assert_eq!(window.find("form-title").label(), Some("Move 1 of 1 email(s) into “Inbox/Project X”?"));
        window.press("escape", cx);
    });
    go(cx);
    assert_eq!(log(&bench).lines().filter(|line| line.starts_with("moved ")).count(), 1);
    step(window, &shell, cx, |window, cx| {
        assert!(window.try_find("form-title").is_none());
        window.dispatch_action(ask_node(&node, "gather"), cx);
    });
    go(cx);
    step(window, &shell, cx, |window, cx| window.click("form-yes", cx));
    go(cx);
    assert_eq!(log(&bench).lines().filter(|line| line.starts_with("moved ")).count(), 2);
    // With all of them there, the menu's item only says so; Return closes what it said.
    step(window, &shell, cx, |window, cx| window.dispatch_action(ask_node(&node, "gather"), cx));
    go(cx);
    step(window, &shell, cx, |window, cx| {
        assert_eq!(window.find("form-title").label(), Some("All 2 email(s) found are in “Inbox/Project X” already"));
        window.press("enter", cx);
    });
    go(cx);
    step(window, &shell, cx, |window, _| assert!(window.try_find("form-title").is_none()));
}

#[gpui_kit::test]
fn what_the_mailbox_folder_holds_and_the_node_does_not_is_saved_after_a_yes(cx: &mut TestAppContext) {
    let bench = Bench::new("collect");
    let (window, shell, node) = chosen(&bench, cx, "Case");
    let at = format!("@{node}");
    bench.run(&["email", "inbox", &at, "--set", "Inbox/Project X"]);
    // One message of the mailbox is in that folder.
    std::fs::write(bench.base.join("mail/mailbox.json"), r#"{"m1":{"id":"m1","folder":"f-x"},"m2":{"id":"m2","folder":"f-inbox"}}"#).unwrap();
    let saved = || bench.run(&["email", "list", &at]).as_array().map_or(0, Vec::len);
    let go = |cx: &mut TestAppContext| {
        cx.run_until_parked();
        settle(window, &shell, cx);
    };
    step(window, &shell, cx, |window, cx| window.dispatch_action(ask_node(&node, "collect"), cx));
    go(cx);
    step(window, &shell, cx, |window, cx| {
        assert_eq!(window.find("form-title").label(), Some("Save 1 email(s) from “Inbox/Project X” into the node?"));
        assert_eq!(window.find("form-yes").label(), Some("Save"));
        let row = window.find("collect-row-0").label().unwrap_or_default().to_string();
        assert!(row.starts_with("Προσφορά: φάση 1 · ") && row.ends_with(" · attachments"), "{row}");
        assert!(window.find("collect-note").label().is_some_and(|note| note.contains("0 of the folder's 1 are saved already")));
        // Escape saves nothing.
        window.press("escape", cx);
    });
    go(cx);
    assert_eq!(saved(), 0);
    step(window, &shell, cx, |window, cx| window.dispatch_action(ask_node(&node, "collect"), cx));
    go(cx);
    step(window, &shell, cx, |window, cx| window.press("enter", cx));
    go(cx);
    assert_eq!(saved(), 1);
    step(window, &shell, cx, |window, cx| {
        assert!(window.try_find("form-title").is_none());
        window.dispatch_action(ask_node(&node, "collect"), cx);
    });
    go(cx);
    step(window, &shell, cx, |window, cx| {
        assert_eq!(window.find("form-title").label(), Some("Nothing new in “Inbox/Project X”"));
        assert_eq!(window.find("form-body").label(), Some("All 1 email(s) of the folder are saved in the node already."));
        window.press("escape", cx);
    });
    go(cx);
    step(window, &shell, cx, |window, _| assert!(window.try_find("form-title").is_none()));
    // Nothing in the mailbox moved for it.
    assert!(!log(&bench).contains("moved "));
}

#[gpui_kit::test]
fn the_header_folds_to_one_line_the_window_is_named_after_its_node_and_comes_back_on_it(cx: &mut TestAppContext) {
    let bench = Bench::new("header");
    let (window, shell, node) = chosen(&bench, cx, "Case");
    bench.run(&["node", "set", &format!("@{node}"), "--status", "open", "--tag", "a", "--tag", "b", "--tag", "c", "--tag", "d"]);
    step(window, &shell, cx, |window, cx| window.dispatch_action(Box::new(shell::Refresh), cx));
    let root = bench.base.join("tree").to_string_lossy().into_owned();
    step(window, &shell, cx, |window, cx| {
        assert_eq!(shell.read(cx).window_title(), format!("Case — {root}"));
        assert!(window.try_find("header-compact").is_none());
        window.click("header-fold", cx);
    });
    step(window, &shell, cx, |window, _| {
        assert_eq!(window.find("header-facts").label(), Some("open · #a · #b · #c · +1"));
        assert_eq!(window.find("node-title").label(), Some("Case"));
        assert_eq!(window.find("mail-menu").label(), Some("Mail never updated"));
    });
    // Another start of the application: the first window is on the node it was on, and the header is still folded.
    let (again, second) = open(&bench, cx);
    settle(again, &second, cx);
    cx.run_until_parked();
    settle(again, &second, cx);
    step(again, &second, cx, |window, cx| {
        assert_eq!(window.find("node-title").label(), Some("Case"));
        assert_eq!(second.read(cx).model().view().selection.as_deref(), Some(node.as_str()));
        assert!(window.try_find("header-compact").is_some());
        window.click("header-fold", cx);
    });
    step(again, &second, cx, |window, _| assert!(window.try_find("header-compact").is_none()));
}
