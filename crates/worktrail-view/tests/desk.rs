//! What is one for the application (upstream: Desk.swift): the windows by id, the one assistant and the window it
//! is shown in, Show Hidden, the launch flags, and what one window tells the others.

mod common;

use common::{Bench, app};
use serde_json::json;
use std::sync::Arc;
use worktrail_view::assistant::talks::{HISTORY_KEY, Status};
use worktrail_view::sheets::AssistantPlacement;
use worktrail_view::worker::Worker;

#[test]
fn windows_are_known_by_id_the_last_one_is_parked_and_a_closed_one_stays_closed() {
    let app = app(Bench::new("windows"), &[]);
    let desk = &app.desk;
    let (one, two) = (desk.next_window(), desk.next_window());
    assert_ne!(one, two);
    let first = desk.model(&one);
    assert!(Arc::ptr_eq(&first, &desk.model(&one)), "a window has one model");
    desk.model(&two);
    desk.appeared(&one);
    desk.appeared(&two);
    assert_eq!(desk.open().len(), 2);
    // Closed while another is open: its model goes, and a late request for it does not put one back.
    desk.closed(&two);
    assert!(desk.existing(&two).is_none());
    let late = desk.model(&two);
    assert!(desk.existing(&two).is_none() && !Arc::ptr_eq(&late, &desk.model(&two)));
    // The last window closed is parked: the next new window is that one again, as it was left.
    desk.closed(&one);
    assert!(desk.open().is_empty());
    assert_eq!(desk.next_window(), one);
    assert!(Arc::ptr_eq(&first, &desk.model(&one)));
    assert_ne!(desk.next_window(), one, "given once");
    desk.closed(&one);
    desk.closed("never opened");
    // The Settings window has a model of its own, no main window's.
    assert_eq!(desk.settings().id, "settings");
    assert!(desk.existing("settings").is_none());
}

#[test]
fn a_window_opens_on_a_node_and_the_assistant_may_ask_for_windows() {
    let app = app(Bench::new("starting"), &[]);
    let node = app.bench.node("/", "Case", "project");
    let id = app.desk.window_on(&node);
    let window = app.desk.model(&id);
    window.start();
    assert_eq!(window.view().selection.as_deref(), Some(node.as_str()));
    assert_eq!(window.view().detail.map(|detail| detail.title), Some("Case".to_string()));
    // A node that is gone meanwhile: the window opens on nothing.
    let gone = app.desk.model(&app.desk.window_on("nowhere"));
    gone.start();
    assert_eq!(gone.view().selection, None);
    // The assistant's `open_windows`: asked through the desk, each given once to the window that opens them.
    app.desk.assistant().start();
    let generation = app.agent.generation();
    app.desk.assistant().line(generation, &json!({ "type": "window", "node": node }).to_string());
    let wanted = app.desk.take_wanted();
    assert_eq!(wanted.len(), 1);
    assert!(app.desk.take_wanted().is_empty());
    let asked = app.desk.model(&wanted[0]);
    asked.start();
    assert_eq!(asked.view().selection.as_deref(), Some(node.as_str()));
}

#[test]
fn the_assistant_is_one_and_belongs_to_the_window_it_was_last_shown_in() {
    let app = app(Bench::new("assistant"), &[]);
    let a = app.bench.node("/", "A", "project");
    let b = app.bench.node("/", "B", "project");
    let (one, two) = (app.desk.model("w1"), app.desk.model("w2"));
    for (window, node) in [(&one, &a), (&two, &b)] {
        app.desk.appeared(&window.id);
        window.start();
        window.select(Some(node));
    }
    assert_eq!(app.agent.starts(), 0, "hidden everywhere: no program");
    one.toggle_assistant();
    assert!(one.owns_assistant() && !two.owns_assistant());
    assert_eq!(app.agent.starts(), 1);
    let generation = app.agent.generation();
    app.desk.assistant().line(generation, r#"{"type":"ready"}"#);
    assert_eq!(app.agent.wire().take()[0], json!({ "type": "open", "focus": { "id": a, "path": "A" } }));
    // Shown in the second window: the first hides it, the same program goes on, and it follows the second.
    two.set_assistant_placement(AssistantPlacement::Window);
    assert_eq!(one.view().assistant_placement, AssistantPlacement::Hidden);
    assert!(two.owns_assistant() && !one.owns_assistant());
    assert_eq!(app.agent.starts(), 1, "never a second program on the one database of conversations");
    assert_eq!(app.agent.wire().take()[0], json!({ "type": "open", "focus": { "id": b, "path": "B" } }));
    // A selection in the window that does not own it tells the assistant nothing.
    one.select(None);
    assert!(app.agent.wire().take().is_empty());
    two.select(Some(&a));
    assert_eq!(app.agent.wire().take()[0]["focus"]["id"], json!(a));
    // The conversation was moved to another node: the owner's window selects it.
    app.desk.assistant().line(generation, &json!({ "type": "transferred", "from": format!("node:{a}"), "focus": { "id": b, "path": "B" } }).to_string());
    assert_eq!(two.view().selection.as_deref(), Some(b.as_str()));
    assert_eq!(one.view().selection, None);
    // Hidden: the program stays for when it is shown again; shown again starts nothing new.
    two.toggle_assistant();
    two.toggle_assistant();
    assert!(app.desk.assistant_owner().is_none());
    assert!(app.desk.assistant().is_started());
    one.toggle_assistant();
    assert_eq!(app.agent.starts(), 1);
    // The owner's window closes while another is open: the assistant is nobody's, and still one.
    app.desk.closed("w1");
    assert!(app.desk.assistant_owner().is_none());
    two.toggle_assistant();
    assert_eq!(app.agent.starts(), 1);
    // The prompts sent are kept in the application's preferences.
    app.desk.assistant().ask("What is new?");
    assert_eq!(common::list_of(&app.store, HISTORY_KEY), ["What is new?"]);
}

#[test]
fn a_change_in_one_window_or_by_the_assistant_is_read_by_the_others() {
    let app = app(Bench::new("changed"), &[]);
    let (one, two) = (app.desk.model("w1"), app.desk.model("w2"));
    for window in [&one, &two] {
        app.desk.appeared(&window.id);
        window.start();
    }
    assert!(one.add_node(None, "Made in one", worktrail_view::models::NodeKind::Project, ""));
    assert_eq!(two.view().roots.iter().map(|root| root.title.as_str()).collect::<Vec<_>>(), ["Made in one"]);
    // The window that changed read once itself; the other read because it was told.
    let trees = |app: &common::App| app.bench.asked().iter().filter(|line| line.starts_with("tree")).count();
    app.bench.forget();
    assert!(two.rename(&two.view().roots[0], "Renamed in two"));
    assert_eq!(one.view().roots[0].title, "Renamed in two");
    assert_eq!(trees(&app), 2);
    // The assistant changed the tree (outside any window): every window on screen reads again, a closed one not.
    app.bench.node("/", "Made by the assistant", "topic");
    app.desk.closed("w2");
    app.desk.assistant().start();
    app.bench.forget();
    app.desk.assistant().line(app.agent.generation(), r#"{"type":"changed"}"#);
    assert_eq!(one.view().roots.len(), 2);
    assert_eq!(trees(&app), 1);
}

#[test]
fn a_new_folder_for_the_tree_drops_the_launch_root_and_starts_the_assistant_over() {
    let bench = Bench::new("root");
    let other = bench.base.join("other");
    std::fs::create_dir_all(&other).unwrap();
    let other = other.to_string_lossy().into_owned();
    let root = bench.root.clone();
    let app = app(bench, &["--verbose", "--root", &root, "--mail-command", "/m"]);
    // Only the three flags are passed on, and they are on every command.
    assert_eq!(app.desk.arguments(), ["--root", root.as_str(), "--mail-command", "/m"]);
    assert_eq!(app.desk.launch_overrides(), ["--root", "--mail-command"]);
    app.bench.node("/", "In the first", "project");
    let (one, two) = (app.desk.model("w1"), app.desk.model("w2"));
    one.start();
    two.start();
    assert!(app.bench.asked().iter().any(|line| line == &format!("tree --json --root {root} --mail-command /m")));
    one.select(Some(&one.view().roots[0].id.clone()));
    one.toggle_assistant();
    let generation = app.agent.generation();
    app.desk.assistant().line(generation, r#"{"type":"ready"}"#);
    assert_eq!(app.desk.assistant().status(), Status::Ready);

    one.use_root(&other);
    // The flag the application was started with no longer holds; every window shows the new tree.
    assert_eq!(app.desk.arguments(), ["--mail-command", "/m"]);
    for window in [&one, &two] {
        let view = window.view();
        assert_eq!(view.root_path, other);
        assert!(view.roots.is_empty() && view.selection.is_none() && view.needs_init);
    }
    assert_eq!(one.view().sheet, Some(worktrail_view::sheets::ActiveSheet::Adopt));
    assert_eq!(two.view().sheet, None, "the list of folders opens in the window where the folder was chosen");
    // The assistant was running: it starts over on the new tree. Not running: it stays stopped.
    assert_eq!(app.agent.starts(), 2);
    assert_eq!(*app.agent.wires.lock().unwrap()[0].stopped.lock().unwrap(), 1);
    app.desk.assistant().shut_down();
    app.desk.root_changed(&root);
    assert_eq!(app.agent.starts(), 2);
    // Settings saved: every window reads again, the Settings window's model too.
    app.bench.forget();
    app.desk.settings_changed();
    assert!(app.bench.asked().iter().filter(|line| line.starts_with("tree")).count() >= 3);
}

#[test]
fn recordings_are_linked_listed_and_unlinked() {
    let app = app(Bench::with_meetings("meetings"), &[]);
    let case = app.bench.node("/", "Case", "project");
    let window = app.desk.model("w1");
    window.start();
    window.select(Some(&case));
    assert_eq!(window.view().error_message, None, "with a meetings folder every part is read");
    let available = window.available_meetings().expect("listed");
    assert_eq!(available.iter().map(|meeting| meeting.folder.as_str()).collect::<Vec<_>>(), ["recording-2026-11-10-10-00"]);
    assert!(available[0].held_by.is_none() && available[0].linked_in.is_empty());
    assert!(window.link_meetings(&available, "kickoff", false));
    let linked = window.view().meetings;
    assert_eq!(linked.len(), 1);
    assert_eq!((linked[0].folder.as_str(), linked[0].node.as_str()), ("recording-2026-11-10-10-00", "Case"));
    assert_eq!(window.available_meetings().unwrap()[0].linked_in, ["Case"]);
    // Read again alone: what the recorder wrote since shows, and nothing else is asked.
    app.bench.forget();
    window.reload_meetings();
    assert_eq!(app.bench.asked(), [format!("meeting list @{case}")]);
    assert!(window.unlink(&linked[0]));
    assert!(window.view().meetings.is_empty());
    assert!(!window.link_meetings(&[], "", true));
}

#[test]
fn a_windows_work_runs_away_from_the_caller_one_after_the_other() {
    let app = app(Bench::new("worker"), &[]);
    let window = app.desk.model("w1");
    let worker = Worker::new("w1");
    for title in ["1 One", "2 Two", "3 Three"] {
        let window = window.clone();
        worker.run(move || {
            window.start();
            window.add_node(None, title, worktrail_view::models::NodeKind::Project, "");
        });
    }
    // The caller is not held; when the worker is idle everything was done, in order.
    worker.idle();
    assert_eq!(window.view().roots.iter().map(|root| root.title.as_str()).collect::<Vec<_>>(), ["1 One", "2 Two", "3 Three"]);
    let added: Vec<String> = app.bench.asked().into_iter().filter(|line| line.starts_with("node add")).collect();
    assert_eq!(added.iter().map(|line| &line[11..16]).collect::<Vec<_>>(), ["1 One", "2 Two", "3 Thr"]);
    assert_eq!(window.view().working, 0);
}
