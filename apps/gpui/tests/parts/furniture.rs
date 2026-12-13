//! What stands around the tree and the node: the start screens, the empty tree, the Explorer's menus, cmux.

use super::*;

#[gpui_kit::test]
fn an_empty_tree_offers_its_three_starts_and_the_plus_menu_compares_the_tree(cx: &mut TestAppContext) {
    let bench = Bench::new("empty-tree");
    bench.run(&["init"]);
    std::fs::create_dir_all(bench.base.join("tree/Loose")).unwrap();
    let (window, shell) = open(&bench, cx);
    settle(window, &shell, cx);
    step(window, &shell, cx, |window, cx| {
        assert_eq!(window.find("empty-folders").label(), Some("Add Folders of tree…"));
        window.click("empty-new", cx);
    });
    step(window, &shell, cx, |window, cx| {
        assert_eq!(window.find("form-title").label(), Some("New project collection"));
        window.press("escape", cx);
    });
    step(window, &shell, cx, |window, cx| window.click("empty-folders", cx));
    cx.run_until_parked();
    step(window, &shell, cx, |window, cx| {
        assert_eq!(window.find("form-title").label(), Some("Which folders are in the tree"));
        window.press("escape", cx);
    });
    // The menu's "Update the Whole Tree From Its Folders", whatever node is chosen.
    step(window, &shell, cx, |window, cx| window.dispatch_action(Box::new(shell::UpdateTree), cx));
    step(window, &shell, cx, |window, cx| {
        assert_eq!(window.find("form-title").label(), Some("The tree was compared with its folders"));
        window.press("enter", cx);
    });
    step(window, &shell, cx, |window, _| assert!(window.try_find("form-title").is_none()));
}

#[gpui_kit::test]
fn a_folder_that_is_no_tree_yet_leads_to_its_folders(cx: &mut TestAppContext) {
    let bench = Bench::new("init-folders");
    std::fs::create_dir_all(bench.base.join("tree/Clients")).unwrap();
    let (window, shell) = open(&bench, cx);
    settle(window, &shell, cx);
    step(window, &shell, cx, |window, cx| {
        assert_eq!(window.find("init-collections").label(), Some("Add Project Collections From Disk…"));
        assert_eq!(window.find("create-root").label(), Some("Start Empty"));
        assert_eq!(window.find("other-root").label(), Some("Another Folder…"));
        window.click("init-folders", cx);
    });
    cx.run_until_parked();
    step(window, &shell, cx, |window, _| assert_eq!(window.find("form-title").label(), Some("Which folders are in the tree")));
}

#[gpui_kit::test]
fn the_menu_of_a_node_leads_to_its_folders_and_cmux_is_started_only_as_the_settings_say(cx: &mut TestAppContext) {
    let mut bench = Bench::new("cmux");
    // A stand-in for cmux: it writes down what it was started with.
    let stand_in = bench.base.join("cmux.sh");
    std::fs::write(&stand_in, format!("#!/bin/sh\necho \"$1\" > '{}'\n", bench.base.join("cmux.log").display())).unwrap();
    std::fs::set_permissions(&stand_in, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
    bench.run(&["init"]);
    let node = bench.node("/", "Case", "project");
    std::fs::create_dir_all(bench.base.join("tree/Case/Part")).unwrap();
    let (window, shell) = open(&bench, cx);
    settle(window, &shell, cx);
    step(window, &shell, cx, |window, cx| window.click(format!("node-{node}"), cx));
    // With no cmux command set nothing starts, and the message names the setting.
    // (An action asked of the window is done when the window next has its turn.)
    cx.update_window(window.into(), |_, window, cx| window.dispatch_action(ask_node(&node, "cmux"), cx)).unwrap();
    cx.run_until_parked();
    let message = refused(window, &shell, cx, |_, _| {});
    assert!(message.starts_with("WORKTRAIL_CMUX_COMMAND is not set"), "{message}");
    assert!(!bench.base.join("cmux.log").exists());
    step(window, &shell, cx, |window, cx| window.click("dismiss-error", cx));
    step(window, &shell, cx, |window, cx| window.dispatch_action(ask_node(&node, "inside"), cx));
    cx.run_until_parked();
    step(window, &shell, cx, |window, cx| {
        assert_eq!(window.find("form-title").label(), Some("Which folders inside “Case” are in the tree"));
        window.press("escape", cx);
    });
    drop((window, shell));
    // Another start, with the setting: the stand-in is started with the node's folder.
    bench.engine.env.push(("WORKTRAIL_CMUX_COMMAND".to_string(), stand_in.to_string_lossy().into_owned()));
    let (window, shell) = open(&bench, cx);
    settle(window, &shell, cx);
    step(window, &shell, cx, |window, cx| window.click(format!("node-{node}"), cx));
    step(window, &shell, cx, |window, cx| window.dispatch_action(ask_node(&node, "cmux"), cx));
    let log = bench.base.join("cmux.log");
    for _ in 0..100 {
        if log.exists() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    assert_eq!(std::fs::read_to_string(&log).unwrap_or_default().trim(), bench.base.join("tree/Case").to_string_lossy());
}

#[gpui_kit::test]
fn a_node_dragged_onto_one_beside_it_takes_its_place_and_an_emptied_search_drops_what_was_found(cx: &mut TestAppContext) {
    let bench = Bench::new("drag");
    bench.run(&["init"]);
    let a = bench.node("/", "A", "folder");
    let b = bench.node("/", "B", "folder");
    let c = bench.node("/", "C", "folder");
    bench.run(&["note", "add", &format!("@{b}"), "μοναδικότητα"]);
    let (window, shell) = open(&bench, cx);
    settle(window, &shell, cx);
    assert_eq!(titles(&bench), ["A", "B", "C"]);
    step(window, &shell, cx, |window, cx| window.drag_to(format!("node-{c}"), format!("node-{a}"), cx));
    cx.run_until_parked();
    settle(window, &shell, cx);
    assert_eq!(titles(&bench), ["C", "A", "B"]);
    // Onto a row below it, a node goes after that row.
    step(window, &shell, cx, |window, cx| window.drag_to(format!("node-{c}"), format!("node-{a}"), cx));
    cx.run_until_parked();
    settle(window, &shell, cx);
    assert_eq!(titles(&bench), ["A", "C", "B"]);
    step(window, &shell, cx, |window, cx| {
        window.click("search", cx);
        window.input("μοναδικότητα", cx);
        window.press("enter", cx);
    });
    step(window, &shell, cx, |window, cx| {
        assert!(window.try_find("hit-0").is_some());
        window.press("cmd-a", cx);
        window.press("backspace", cx);
    });
    cx.run_until_parked();
    settle(window, &shell, cx);
    step(window, &shell, cx, |window, _| {
        assert!(window.try_find("hit-0").is_none());
        assert!(window.try_find(format!("node-{a}")).is_some());
    });
}

#[gpui_kit::test]
fn a_collection_from_elsewhere_leaves_the_tree_from_its_menu_and_its_folder_stays(cx: &mut TestAppContext) {
    let bench = Bench::new("untop");
    bench.run(&["init"]);
    let outside = bench.base.join("Αρχείο");
    std::fs::create_dir_all(&outside).unwrap();
    bench.run(&["top", "add", &outside.to_string_lossy(), "--kind", "folder"]);
    let tops = || bench.run(&["top", "list"]).as_array().unwrap().len();
    assert_eq!(tops(), 1);
    let id = bench.run(&["tree", "--json"])["children"][0]["id"].as_str().unwrap().to_string();
    let (window, shell) = open(&bench, cx);
    settle(window, &shell, cx);
    step(window, &shell, cx, |window, cx| window.dispatch_action(ask_node(&id, "untop"), cx));
    cx.run_until_parked();
    settle(window, &shell, cx);
    assert_eq!(tops(), 0);
    assert!(outside.is_dir());
    step(window, &shell, cx, |window, _| assert!(window.try_find(format!("node-{id}")).is_none()));
}
