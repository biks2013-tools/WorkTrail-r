//! What the window remembers of the lists, for the next start: kept in the preferences, never in the tree.

use super::*;

fn go(window: WindowHandle<Root>, shell: &Entity<Shell>, cx: &mut TestAppContext, act: impl FnOnce(&mut gpui_kit::Window, &mut gpui_kit::App)) {
    cx.update_window(window.into(), |_, window, cx| act(window, cx)).unwrap();
    for _ in 0..3 {
        cx.run_until_parked();
        settle(window, shell, cx);
    }
}

fn bar(what: &'static str) -> Box<dyn gpui_kit::Action> {
    ask_row("bar", "", what)
}

#[gpui_kit::test]
fn the_lists_are_as_they_were_left_at_the_next_start(cx: &mut TestAppContext) {
    let bench = Bench::new("remembered");
    bench.run(&["init"]);
    bench.node("/", "Other", "folder");
    let node = bench.node("/", "Case", "project");
    let inside = bench.node("Case", "Inside", "topic");
    let old = bench.node("Case", "Old", "topic");
    bench.run(&["node", "archive", &format!("@{old}")]);
    let folder = PathBuf::from(bench.run(&["node", "show", &format!("@{node}")])["folder"].as_str().unwrap());
    std::fs::create_dir_all(folder.join("Sub")).unwrap();
    std::fs::write(folder.join("Sub/c.txt"), "c").unwrap();
    std::fs::create_dir_all(folder.join("_documents")).unwrap();
    for name in ["α.txt", "β.txt", "γ.txt"] {
        std::fs::write(folder.join("_documents").join(name), name).unwrap();
    }
    let at = format!("@{node}");
    bench.run(&["doc", "folder", "add", &at, "Συμβάσεις"]);
    bench.run(&["doc", "move", &at, "α.txt", "--to", "Συμβάσεις"]);
    bench.run(&["doc", "archive", &at, "γ.txt"]);
    bench.run(&["email", "add", &at, "m1"]);
    bench.run(&["email", "add", &at, "m2"]);
    bench.run(&["email", "folder", "add", &at, "Τελικά"]);
    recording(&bench, "recording-2026-11-10-10-00");
    bench.run(&["meeting", "link", &at, "recording-2026-11-10-10-00"]);
    let (window, shell) = open(&bench, cx);
    settle(window, &shell, cx);
    let row = |id: &str| gpui_kit::SharedString::from(format!("node-{id}"));
    go(window, &shell, cx, |window, cx| window.click(row(&node), cx));
    // Every list is changed from how it starts.
    go(window, &shell, cx, |window, cx| window.click("tab-files", cx));
    go(window, &shell, cx, |window, cx| window.click("files-collapse", cx));
    go(window, &shell, cx, |window, cx| window.click("tab-documents", cx));
    go(window, &shell, cx, |window, cx| window.dispatch_action(bar("sort-date"), cx));
    go(window, &shell, cx, |window, cx| window.click("folder-0", cx));
    go(window, &shell, cx, |window, cx| window.click("documents-history", cx));
    go(window, &shell, cx, |window, cx| window.click("tab-emails", cx));
    go(window, &shell, cx, |window, cx| window.click("emails-order", cx));
    go(window, &shell, cx, |window, cx| window.click("emails-expand", cx));
    go(window, &shell, cx, |window, cx| window.click("mailfolder-0", cx));
    // The open folder keeps being open under another name.
    go(window, &shell, cx, |window, cx| window.dispatch_action(ask_row("mailfolder", "Τελικά", "rename"), cx));
    go(window, &shell, cx, |window, cx| {
        window.input("Οριστικά", cx);
        window.press("enter", cx);
    });
    go(window, &shell, cx, |window, cx| window.click("tab-attachments", cx));
    go(window, &shell, cx, |window, cx| window.click("attachments-by-size", cx));
    go(window, &shell, cx, |window, cx| window.click("tab-meetings", cx));
    go(window, &shell, cx, |window, cx| window.click("meetings-order", cx));
    go(window, &shell, cx, |window, cx| window.click("show-hidden", cx));
    // The tree: the node is closed, its History row opened.
    go(window, &shell, cx, |_, cx| shell.read(cx).model().set_collapsed(&node, true));
    drop(shell);
    // Another start of the application.
    let (window, shell) = open(&bench, cx);
    settle(window, &shell, cx);
    go(window, &shell, cx, |_, _| {});
    go(window, &shell, cx, |window, cx| {
        assert_eq!(window.find("show-hidden").label(), Some("Hide Hidden"));
        assert!(window.try_find(row(&inside)).is_none(), "the node is still closed");
        shell.read(cx).model().set_collapsed(&node, false);
    });
    go(window, &shell, cx, |window, cx| {
        assert!(window.try_find(row(&inside)).is_some());
        window.click("tab-files", cx);
    });
    go(window, &shell, cx, |window, cx| {
        assert!(shell.read(cx).listed().len() == 1, "the folder of files is still closed: {:?}", shell.read(cx).listed());
        window.click("tab-documents", cx);
    });
    go(window, &shell, cx, |window, cx| {
        assert_eq!(window.find("documents-sort").label(), Some("Sort: Newest First"));
        assert_eq!(window.find("folder-0").label(), Some("Συμβάσεις · 1 · closed"));
        assert_eq!(shell.read(cx).listed().len(), 2, "β, and γ under the open History row");
        window.click("tab-emails", cx);
    });
    go(window, &shell, cx, |window, cx| {
        assert_eq!(window.find("emails-order").label(), Some("Oldest First"));
        assert!(window.find("conversation-0").label().is_some_and(|label| label.ends_with("open")));
        assert_eq!(window.find("mailfolder-0").label(), Some("Οριστικά · 0 · open"));
        window.click("tab-attachments", cx);
    });
    go(window, &shell, cx, |window, cx| {
        assert_eq!(window.find("attachments-by-size").label(), Some("Size ↑"));
        window.click("tab-meetings", cx);
    });
    go(window, &shell, cx, |window, _| assert_eq!(window.find("meetings-order").label(), Some("Oldest First")));
    // Nothing of it was written into the tree.
    let marker = std::fs::read_to_string(folder.join("node.json")).unwrap();
    assert!(!marker.contains("closed") && !marker.contains("sort") && !marker.contains("oldestFirst"));
}
