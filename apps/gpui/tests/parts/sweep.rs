//! The items of menus that do the same act as another one already tested, each asked once here: the marks, the
//! filters, the documents' kinds, the attachments' items, the pages' requests, the assistant's menus.

use super::*;
use serde_json::json;

fn go(window: WindowHandle<Root>, shell: &Entity<Shell>, cx: &mut TestAppContext, act: impl FnOnce(&mut gpui_kit::Window, &mut gpui_kit::App)) {
    cx.update_window(window.into(), |_, window, cx| act(window, cx)).unwrap();
    for _ in 0..3 {
        cx.run_until_parked();
        settle(window, shell, cx);
    }
    // Past the waits the window keeps (the comparison of versions is asked 0.3 s after a document is shown).
    cx.executor().advance_clock(std::time::Duration::from_millis(400));
    cx.run_until_parked();
    settle(window, shell, cx);
}

fn row(list: &'static str, key: &str, what: &str) -> Box<dyn gpui_kit::Action> {
    Box::new(RowDo { row: list.into(), key: key.to_string().into(), what: what.to_string().into() })
}

#[gpui_kit::test]
fn every_mark_and_filter_of_files_and_the_new_documents(cx: &mut TestAppContext) {
    let bench = Bench::new("sweep-files");
    bench.run(&["init"]);
    let node = bench.node("/", "Case", "project");
    let folder = PathBuf::from(bench.run(&["node", "show", &format!("@{node}")])["folder"].as_str().unwrap());
    std::fs::create_dir_all(folder.join("Sub")).unwrap();
    for name in ["a.txt", "b.txt", "Sub/c.txt"] {
        std::fs::write(folder.join(name), name).unwrap();
    }
    let (window, shell) = open(&bench, cx);
    settle(window, &shell, cx);
    go(window, &shell, cx, |window, cx| window.click(format!("node-{node}"), cx));
    go(window, &shell, cx, |window, cx| window.click("tab-files", cx));
    let key = |path: &str, cx: &mut TestAppContext| cx.update(|cx| shell.read(cx).model().view().files.iter().find(|file| file.path == path).map(|file| file.file.clone()).unwrap());
    let role = |path: &str, cx: &mut TestAppContext| cx.update(|cx| shell.read(cx).model().view().files.iter().find(|file| file.path == path).and_then(|file| file.role));
    // Each mark from the row's menu, and from the bar's menu; "Not Marked" takes it away.
    for (mark, wanted) in [("meeting", FileRole::Meeting), ("email", FileRole::Email), ("attachment", FileRole::Attachment)] {
        let a = key("a.txt", cx);
        go(window, &shell, cx, |window, cx| window.dispatch_action(row("file", &a, &format!("mark-{mark}")), cx));
        assert_eq!(role("a.txt", cx), Some(wanted), "{mark}");
        // The filter of that mark lists it alone (with the folders above none).
        go(window, &shell, cx, |window, cx| window.dispatch_action(row("bar", "", &format!("filter-{mark}")), cx));
        cx.update(|cx| assert_eq!(shell.read(cx).listed(), std::slice::from_ref(&a), "{mark}"));
        go(window, &shell, cx, |window, cx| window.dispatch_action(row("bar", "", "filter-all"), cx));
    }
    let a = key("a.txt", cx);
    go(window, &shell, cx, |window, cx| window.dispatch_action(row("file", &a, "mark-none"), cx));
    assert_eq!(role("a.txt", cx), None);
    // The bar's Mark As on the chosen ones; then Not Marked from the bar.
    let at = cx_index(&shell, &a, cx);
    go(window, &shell, cx, |window, cx| window.click(format!("file-{at}"), cx));
    for (mark, wanted) in [("meeting", FileRole::Meeting), ("email", FileRole::Email), ("attachment", FileRole::Attachment)] {
        go(window, &shell, cx, |window, cx| window.dispatch_action(row("bar", "", &format!("mark-{mark}")), cx));
        assert_eq!(role("a.txt", cx), Some(wanted), "bar {mark}");
    }
    go(window, &shell, cx, |window, cx| window.dispatch_action(row("bar", "", "mark-none"), cx));
    assert_eq!(role("a.txt", cx), None);
    // Hidden, then shown again from its menu; the path in the node copied; to the top of the node.
    let c = key("Sub/c.txt", cx);
    go(window, &shell, cx, |window, cx| window.dispatch_action(row("file", &c, "hide"), cx));
    go(window, &shell, cx, |window, cx| window.dispatch_action(row("bar", "", "show-hidden"), cx));
    go(window, &shell, cx, |window, cx| window.dispatch_action(row("file", &c, "show"), cx));
    assert!(cx.update(|cx| shell.read(cx).model().view().files.iter().all(|file| !file.is_hidden())));
    go(window, &shell, cx, |window, cx| window.dispatch_action(row("file", &c, "copy-node-path"), cx));
    assert_eq!(cx.read_from_clipboard().and_then(|item| item.text()), Some("Sub/c.txt".to_string()));
    go(window, &shell, cx, |window, cx| window.dispatch_action(row("file", &c, "move:"), cx));
    assert!(folder.join("c.txt").exists() && !folder.join("Sub/c.txt").exists());
    // The bar's Refresh reads the folder again.
    std::fs::write(folder.join("d.txt"), "d").unwrap();
    go(window, &shell, cx, |window, cx| window.click("files-refresh", cx));
    assert!(cx.update(|cx| shell.read(cx).model().view().files.iter().any(|file| file.path == "d.txt")));
    // Documents: an Excel workbook and a PowerPoint presentation, each named in its sheet.
    go(window, &shell, cx, |window, cx| window.click("tab-documents", cx));
    for (what, title, name, made) in [("new-excel", "New Excel workbook", "Πίνακας", "Πίνακας.xlsx"), ("new-powerpoint", "New PowerPoint presentation", "Παρουσίαση", "Παρουσίαση.pptx")] {
        go(window, &shell, cx, |window, cx| window.dispatch_action(row("bar", "", what), cx));
        go(window, &shell, cx, |window, cx| {
            assert_eq!(window.find("form-title").label(), Some(title));
            window.input(name, cx);
            window.press("enter", cx);
        });
        assert!(folder.join("_documents").join(made).exists(), "{made}");
    }
    // Its line: Rename… and Move to Trash… of one kept in the documents' folder.
    let doc = cx.update(|cx| shell.read(cx).model().view().documents.iter().position(|document| document.name == "Πίνακας.xlsx").unwrap());
    go(window, &shell, cx, |window, cx| window.click(format!("document-{doc}"), cx));
    go(window, &shell, cx, |window, cx| window.click("doc-rename", cx));
    go(window, &shell, cx, |window, cx| {
        assert_eq!(window.find("form-title").label(), Some("Rename “Πίνακας.xlsx” (its extension stays)"));
        window.press("escape", cx);
    });
    go(window, &shell, cx, |window, cx| window.click("doc-trash", cx));
    go(window, &shell, cx, |window, cx| {
        assert!(window.try_find("confirmation-title").is_some());
        window.press("escape", cx);
    });
    assert!(folder.join("_documents/Πίνακας.xlsx").exists());
}

fn cx_index(shell: &Entity<Shell>, key: &str, cx: &mut TestAppContext) -> usize {
    cx.update(|cx| shell.read(cx).listed().iter().position(|one| one == key).unwrap())
}

#[gpui_kit::test]
fn the_items_of_emails_and_attachments_that_repeat_other_acts(cx: &mut TestAppContext) {
    let bench = Bench::new("sweep-mail");
    bench.run(&["init"]);
    let node = bench.node("/", "Mail", "project");
    bench.run(&["email", "add", &format!("@{node}"), "m1"]);
    bench.run(&["email", "add", &format!("@{node}"), "m2"]);
    bench.run(&["email", "folder", "add", &format!("@{node}"), "Κενός"]);
    let empty = bench.node("/", "Empty", "project");
    let (window, shell) = open(&bench, cx);
    settle(window, &shell, cx);
    go(window, &shell, cx, |window, cx| window.click(format!("node-{node}"), cx));
    go(window, &shell, cx, |window, cx| window.click("tab-emails", cx));
    let emails = |cx: &mut TestAppContext| cx.update(|cx| shell.read(cx).model().view().emails.clone());
    // An empty folder says where emails go; a folder's menu makes another.
    go(window, &shell, cx, |window, cx| window.click("mailfolder-0", cx));
    go(window, &shell, cx, |window, cx| {
        assert_eq!(window.find("mailfolder-0-empty").label(), Some("Empty: drag emails here"));
        window.dispatch_action(row("mailfolder", "Κενός", "new"), cx);
    });
    go(window, &shell, cx, |window, cx| {
        assert_eq!(window.find("form-title").label(), Some("New Folder"));
        window.press("escape", cx);
    });
    // The invitation hidden by the Hidden menu, then all shown again.
    go(window, &shell, cx, |window, cx| window.dispatch_action(row("bar", "", "hide-invitations"), cx));
    assert_eq!(emails(cx).iter().filter(|email| email.is_hidden()).map(|email| email.key.clone()).collect::<Vec<_>>(), ["604b99d1a0"]);
    // The whole conversation hidden from its menu, and its hidden messages shown again.
    let conversation = cx.update(|cx| shell.read(cx).listed()).into_iter().find(|key| key.starts_with("c|")).unwrap_or_default();
    go(window, &shell, cx, |window, cx| window.dispatch_action(row("bar", "", "show-all"), cx));
    if !conversation.is_empty() {
        go(window, &shell, cx, |window, cx| window.dispatch_action(row("conversation", &conversation, "hide"), cx));
        assert!(emails(cx).iter().all(|email| email.is_hidden()));
        go(window, &shell, cx, |window, cx| window.dispatch_action(row("conversation", &conversation, "show"), cx));
        assert!(emails(cx).iter().all(|email| !email.is_hidden()));
    }
    // Attachments: Not a Document, to no folder, back from History one at a time; "No attachments" elsewhere.
    go(window, &shell, cx, |window, cx| window.click("tab-attachments", cx));
    let attachments = |cx: &mut TestAppContext| cx.update(|cx| shell.read(cx).model().view().attachments.clone());
    let first = attachments(cx)[0].file.clone();
    for what in ["mark", "unmark"] {
        go(window, &shell, cx, |window, cx| window.dispatch_action(row("attachment", &first, what), cx));
    }
    assert!(!attachments(cx).iter().find(|one| one.file == first).unwrap().is_document());
    go(window, &shell, cx, |window, cx| window.dispatch_action(row("attachment", &first, "move:Κενός"), cx));
    go(window, &shell, cx, |window, cx| window.dispatch_action(row("attachment", &first, "move-none"), cx));
    assert!(attachments(cx).iter().find(|one| one.file == first).unwrap().folder_name().is_empty());
    go(window, &shell, cx, |window, cx| window.dispatch_action(row("attachment", &first, "history"), cx));
    go(window, &shell, cx, |window, cx| window.dispatch_action(row("attachment", &first, "back"), cx));
    assert!(!attachments(cx).iter().find(|one| one.file == first).unwrap().is_archived());
    go(window, &shell, cx, |window, cx| window.click(format!("node-{empty}"), cx));
    go(window, &shell, cx, |window, cx| window.click("tab-attachments", cx));
    go(window, &shell, cx, |window, _| assert_eq!(window.find("attachments-none").label(), Some("No attachments")));
    let _ = json!({});
}

#[gpui_kit::test]
fn a_reference_back_goes_to_its_node_and_an_empty_node_says_so(cx: &mut TestAppContext) {
    let bench = Bench::new("sweep-references");
    bench.run(&["init"]);
    let a = bench.node("/", "A", "project");
    let b = bench.node("/", "B", "project");
    bench.run(&["ref", "add", &format!("@{a}"), &format!("@{b}")]);
    bench.run(&["email", "add", &format!("@{b}"), "m1"]);
    let (window, shell) = open(&bench, cx);
    settle(window, &shell, cx);
    go(window, &shell, cx, |window, cx| window.click(format!("node-{b}"), cx));
    go(window, &shell, cx, |window, cx| window.click("tab-references", cx));
    go(window, &shell, cx, |window, cx| {
        assert!(window.find("reference-from-0").label().is_some_and(|said| said.contains('A')));
        window.click("reference-from-0", cx);
    });
    cx.update(|cx| assert_eq!(shell.read(cx).model().view().selection.as_deref(), Some(a.as_str())));
    // A node with no documents says so.
    go(window, &shell, cx, |window, cx| window.click("tab-documents", cx));
    go(window, &shell, cx, |window, _| assert_eq!(window.find("documents-none").label(), Some("No documents")));
    // The card's Clean Disclaimers…, for this email alone: nothing found in it.
    go(window, &shell, cx, |window, cx| window.click(format!("node-{b}"), cx));
    go(window, &shell, cx, |window, cx| window.click("tab-emails", cx));
    go(window, &shell, cx, |window, cx| window.click("email-0", cx));
    go(window, &shell, cx, |window, cx| window.click("email-clean", cx));
    go(window, &shell, cx, |window, cx| {
        assert_eq!(window.find("form-title").label(), Some("No disclaimers found"));
        window.press("escape", cx);
    });
}

#[gpui_kit::test]
fn what_opens_outside_is_the_right_thing(cx: &mut TestAppContext) {
    use worktrail_gpui::shell::DryOpen;
    use worktrail_view::workspace::Open;
    let bench = Bench::new("sweep-open");
    bench.run(&["init"]);
    let node = bench.node("/", "Case", "project");
    bench.run(&["email", "add", &format!("@{node}"), "m1"]);
    let folder = PathBuf::from(bench.run(&["node", "show", &format!("@{node}")])["folder"].as_str().unwrap());
    std::fs::write(folder.join("a.txt"), "a").unwrap();
    std::fs::create_dir_all(folder.join("_documents")).unwrap();
    std::fs::write(folder.join("_documents/d.txt"), "d").unwrap();
    recording(&bench, "recording-2026-11-10-10-00");
    bench.run(&["meeting", "link", &format!("@{node}"), "recording-2026-11-10-10-00"]);
    let (window, shell) = open(&bench, cx);
    let opened: std::sync::Arc<std::sync::Mutex<Vec<Open>>> = std::sync::Arc::default();
    let kept = opened.clone();
    cx.update(|cx| cx.set_global(DryOpen(kept)));
    let last = |cx: &mut TestAppContext| {
        cx.run_until_parked();
        opened.lock().unwrap().pop()
    };
    let finder = |path: &std::path::Path| Some(Open::Finder(path.to_string_lossy().into_owned()));
    let file = |path: &std::path::Path| Some(Open::File(path.to_string_lossy().into_owned()));
    settle(window, &shell, cx);
    go(window, &shell, cx, |window, cx| window.click(format!("node-{node}"), cx));
    // The node: Show in Finder from its menu and from the Node menu's command.
    go(window, &shell, cx, |window, cx| window.dispatch_action(Box::new(NodeDo { id: node.clone().into(), what: "finder".into() }), cx));
    assert_eq!(last(cx), finder(&folder));
    go(window, &shell, cx, |window, cx| window.dispatch_action(Box::new(worktrail_gpui::keys::Operate::of(ShortcutAction::ShowInFinder)), cx));
    assert_eq!(last(cx), finder(&folder));
    // Files: the bar's Folder; a row's Open and Show in Finder.
    go(window, &shell, cx, |window, cx| window.click("tab-files", cx));
    go(window, &shell, cx, |window, cx| window.click("files-folder", cx));
    assert_eq!(last(cx), finder(&folder));
    let a = folder.join("a.txt").to_string_lossy().into_owned();
    let key = cx.update(|cx| shell.read(cx).model().view().files.iter().find(|one| one.path == "a.txt").map(|one| one.file.clone()).unwrap());
    go(window, &shell, cx, |window, cx| window.dispatch_action(row("file", &key, "open"), cx));
    assert_eq!(last(cx).map(|open| matches!(open, Open::File(ref path) if path.ends_with("a.txt"))), Some(true), "{a}");
    go(window, &shell, cx, |window, cx| window.dispatch_action(row("file", &key, "finder"), cx));
    assert!(matches!(last(cx), Some(Open::Finder(path)) if path.ends_with("a.txt")));
    // Documents: the bar's Folder; a row's Open; the document line's Open and Show in Finder.
    go(window, &shell, cx, |window, cx| window.click("tab-documents", cx));
    go(window, &shell, cx, |window, cx| window.click("documents-folder", cx));
    assert!(matches!(last(cx), Some(Open::Finder(_))));
    let doc = cx.update(|cx| shell.read(cx).model().view().documents.iter().find(|one| one.name == "d.txt").map(|one| one.file.clone()).unwrap());
    go(window, &shell, cx, |window, cx| window.dispatch_action(row("document", &doc, "open"), cx));
    assert_eq!(last(cx), file(std::path::Path::new(&doc)));
    go(window, &shell, cx, |window, cx| window.dispatch_action(row("document", &doc, "finder"), cx));
    assert_eq!(last(cx), finder(std::path::Path::new(&doc)));
    let at = cx.update(|cx| shell.read(cx).model().view().documents.iter().position(|one| one.name == "d.txt").unwrap());
    go(window, &shell, cx, |window, cx| window.click(format!("document-{at}"), cx));
    go(window, &shell, cx, |window, cx| window.click("doc-open", cx));
    assert_eq!(last(cx), file(std::path::Path::new(&doc)));
    go(window, &shell, cx, |window, cx| window.click("doc-finder", cx));
    assert_eq!(last(cx), finder(std::path::Path::new(&doc)));
    // Attachments: Open and Show in Finder; the email's Show in Finder.
    go(window, &shell, cx, |window, cx| window.click("tab-attachments", cx));
    let attachment = cx.update(|cx| shell.read(cx).model().view().attachments[0].file.clone());
    go(window, &shell, cx, |window, cx| window.dispatch_action(row("attachment", &attachment, "open"), cx));
    assert_eq!(last(cx), file(std::path::Path::new(&attachment)));
    go(window, &shell, cx, |window, cx| window.dispatch_action(row("attachment", &attachment, "finder"), cx));
    assert_eq!(last(cx), finder(std::path::Path::new(&attachment)));
    let email = cx.update(|cx| shell.read(cx).model().view().emails[0].id());
    go(window, &shell, cx, |window, cx| window.click("tab-emails", cx));
    go(window, &shell, cx, |window, cx| window.dispatch_action(row("email", &email, "finder"), cx));
    let shown = last(cx);
    assert!(matches!(&shown, Some(Open::Finder(path)) if path.contains("478e6fdafe")), "{shown:?}");
    // Meetings: its folder; Show in Finder.
    go(window, &shell, cx, |window, cx| window.click("tab-meetings", cx));
    let meeting = cx.update(|cx| shell.read(cx).listed()[0].clone());
    go(window, &shell, cx, |window, cx| window.dispatch_action(row("meeting", &meeting, "folder"), cx));
    assert!(matches!(last(cx), Some(Open::File(path) | Open::Finder(path)) if path.contains("recording-2026-11-10-10-00")));
    go(window, &shell, cx, |window, cx| window.dispatch_action(row("meeting", &meeting, "finder"), cx));
    assert!(matches!(last(cx), Some(Open::Finder(path)) if path.contains("recording-2026-11-10-10-00")));
}

#[gpui_kit::test]
fn the_explorer_keys_and_menu_items_and_the_notes_forms(cx: &mut TestAppContext) {
    use worktrail_gpui::shell::DryOpen;
    let bench = Bench::new("sweep-explorer");
    bench.run(&["init"]);
    let top = bench.node("/", "Top", "folder");
    let inside = bench.node("Top", "Inside", "project");
    let second = bench.node("Top", "Second", "project");
    let folder = PathBuf::from(bench.run(&["node", "show", &format!("@{inside}")])["folder"].as_str().unwrap());
    std::fs::write(folder.join("a.txt"), "a").unwrap();
    recording(&bench, "recording-2026-11-10-10-00");
    bench.run(&["meeting", "link", &format!("@{inside}"), "recording-2026-11-10-10-00"]);
    let (window, shell) = open(&bench, cx);
    cx.update(|cx| cx.set_global(DryOpen::default()));
    settle(window, &shell, cx);
    let selected = |cx: &mut TestAppContext| cx.update(|cx| shell.read(cx).model().view().selection.clone());
    let closed = |id: &str, cx: &mut TestAppContext| cx.update(|cx| shell.read(cx).model().view().collapsed.contains(id));
    // ← closes an open node, then goes to the parent; → opens a closed one and stays.
    go(window, &shell, cx, |window, cx| window.click(format!("node-{top}"), cx));
    go(window, &shell, cx, |window, cx| window.press("left", cx));
    assert!(closed(&top, cx));
    go(window, &shell, cx, |window, cx| window.press("right", cx));
    assert!(!closed(&top, cx));
    assert_eq!(selected(cx).as_deref(), Some(top.as_str()));
    go(window, &shell, cx, |window, cx| window.click(format!("node-{inside}"), cx));
    go(window, &shell, cx, |window, cx| window.press("left", cx));
    assert_eq!(selected(cx).as_deref(), Some(top.as_str()), "a leaf: ← goes to its parent");
    // Move Down from the node's menu; Open in New Window; Update From Its Folders.
    go(window, &shell, cx, |window, cx| window.dispatch_action(Box::new(NodeDo { id: inside.clone().into(), what: "down".into() }), cx));
    let children = cx.update(|cx| shell.read(cx).model().view().roots.iter().find(|root| root.id == top).map(|root| root.children.iter().map(|child| child.id.clone()).collect::<Vec<_>>()).unwrap_or_default());
    assert_eq!(children, [second.clone(), inside.clone()], "Inside moved down past Second");
    let before = cx.update(|cx| cx.windows().len());
    go(window, &shell, cx, |window, cx| window.dispatch_action(Box::new(NodeDo { id: second.clone().into(), what: "window".into() }), cx));
    assert_eq!(cx.update(|cx| cx.windows().len()), before + 1);
    go(window, &shell, cx, |window, cx| window.dispatch_action(Box::new(NodeDo { id: inside.clone().into(), what: "update".into() }), cx));
    go(window, &shell, cx, |window, cx| {
        assert!(window.try_find("form-title").is_some(), "the sheet of what was found in the folders");
        window.press("escape", cx);
    });
    // Notes of a file, an attachment, an email: each its form; a folder made inside, beside a file.
    go(window, &shell, cx, |window, cx| window.click(format!("node-{inside}"), cx));
    go(window, &shell, cx, |window, cx| window.click("tab-files", cx));
    let key = cx.update(|cx| shell.read(cx).model().view().files.iter().find(|one| one.path == "a.txt").map(|one| one.file.clone()).unwrap());
    go(window, &shell, cx, |window, cx| window.dispatch_action(row("file", &key, "note"), cx));
    go(window, &shell, cx, |window, cx| {
        assert!(window.find("form-title").label().is_some_and(|title| title.contains("a.txt")), "{:?}", window.find("form-title").label());
        window.input("σημείωση", cx);
        window.press("cmd-enter", cx);
    });
    assert!(cx.update(|cx| shell.read(cx).model().view().files.iter().any(|one| one.path == "a.txt" && one.note.as_deref() == Some("σημείωση"))));
    go(window, &shell, cx, |window, cx| window.dispatch_action(row("file", &key, "mkdir"), cx));
    go(window, &shell, cx, |window, cx| {
        assert_eq!(window.find("form-title").label(), Some("New folder"));
        window.press("escape", cx);
    });
    // Meetings: the transcript and the minutes open as files.
    go(window, &shell, cx, |window, cx| window.click("tab-meetings", cx));
    let meeting = cx.update(|cx| shell.read(cx).listed()[0].clone());
    go(window, &shell, cx, |window, cx| window.dispatch_action(row("meeting", &meeting, "open"), cx));
    let opened = cx.update(|cx| cx.global::<DryOpen>().0.lock().unwrap().pop());
    assert!(matches!(&opened, Some(worktrail_view::workspace::Open::File(path)) if path.ends_with(".transcript.txt")), "{opened:?}");
}

#[gpui_kit::test]
fn the_last_items_that_repeat_other_acts(cx: &mut TestAppContext) {
    let bench = Bench::new("sweep-last");
    bench.run(&["init"]);
    let node = bench.node("/", "Mail", "project");
    bench.run(&["email", "add", &format!("@{node}"), "m1"]);
    bench.run(&["email", "folder", "add", &format!("@{node}"), "Φάκελος"]);
    let (window, shell) = open(&bench, cx);
    settle(window, &shell, cx);
    go(window, &shell, cx, |window, cx| window.click(format!("node-{node}"), cx));
    let title = |window: &mut gpui_kit::Window| window.find("form-title").label().unwrap_or_default().to_string();
    // The toolbar's Settings opens the Settings window.
    let before = cx.update(|cx| cx.windows().len());
    go(window, &shell, cx, |window, cx| window.click("toolbar-settings", cx));
    assert_eq!(cx.update(|cx| cx.windows().len()), before + 1);
    // Attachments: the bar's New Folder…, a folder's Rename / Remove / New Folder…, a file's note, to a new folder.
    go(window, &shell, cx, |window, cx| window.click("tab-attachments", cx));
    let checks: [(Box<dyn gpui_kit::Action>, &str); 4] = [
        (row("bar", "", "mail-new-folder"), "New Folder"),
        (row("mailfolder", "Φάκελος", "rename"), "Rename “Φάκελος”"),
        (row("mailfolder", "Φάκελος", "remove"), "Remove the Folder “Φάκελος”?"),
        (row("mailfolder", "Φάκελος", "new"), "New Folder"),
    ];
    for (action, wanted) in checks {
        go(window, &shell, cx, |window, cx| window.dispatch_action(action, cx));
        go(window, &shell, cx, |window, cx| {
            assert_eq!(title(window), wanted);
            window.press("escape", cx);
        });
    }
    go(window, &shell, cx, |window, cx| window.click("attachments-new-folder", cx));
    go(window, &shell, cx, |window, cx| {
        assert_eq!(title(window), "New Folder");
        window.press("escape", cx);
    });
    let attachment = cx.update(|cx| shell.read(cx).model().view().attachments[0].file.clone());
    go(window, &shell, cx, |window, cx| window.dispatch_action(row("attachment", &attachment, "note"), cx));
    go(window, &shell, cx, |window, cx| {
        assert!(title(window).contains("Note") || title(window).contains("note"), "{}", title(window));
        window.press("escape", cx);
    });
    go(window, &shell, cx, |window, cx| window.dispatch_action(row("attachment", &attachment, "move-new"), cx));
    go(window, &shell, cx, |window, cx| {
        assert_eq!(window.find("form-yes").label(), Some("Create and Move"));
        window.press("escape", cx);
    });
    // Emails: an email's note; the Hidden menu's Show Hidden.
    go(window, &shell, cx, |window, cx| window.click("tab-emails", cx));
    let email = cx.update(|cx| shell.read(cx).model().view().emails[0].id());
    go(window, &shell, cx, |window, cx| window.dispatch_action(row("email", &email, "note"), cx));
    go(window, &shell, cx, |window, cx| {
        assert!(title(window).to_lowercase().contains("note"), "{}", title(window));
        window.press("escape", cx);
    });
    let hidden = cx.update(|cx| shell.read(cx).model().show_hidden());
    go(window, &shell, cx, |window, cx| window.dispatch_action(row("bar", "", "show-hidden"), cx));
    assert_ne!(cx.update(|cx| shell.read(cx).model().show_hidden()), hidden);
    // References: the bar's Add Reference….
    go(window, &shell, cx, |window, cx| window.click("tab-references", cx));
    go(window, &shell, cx, |window, cx| window.click("add-reference", cx));
    go(window, &shell, cx, |window, cx| {
        assert_eq!(title(window), "Add a reference to…");
        window.press("escape", cx);
    });
}

#[gpui_kit::test]
fn a_double_click_opens_and_the_notes_are_dated_entries(cx: &mut TestAppContext) {
    use worktrail_gpui::shell::DryOpen;
    use worktrail_view::workspace::Open;
    let bench = Bench::new("sweep-decided");
    bench.run(&["init"]);
    let node = bench.node("/", "Case", "project");
    bench.run(&["email", "add", &format!("@{node}"), "m1"]);
    bench.run(&["email", "add", &format!("@{node}"), "m2"]);
    bench.run(&["note", "add", &format!("@{node}"), "Πρώτη **σημείωση**"]);
    let folder = PathBuf::from(bench.run(&["node", "show", &format!("@{node}")])["folder"].as_str().unwrap());
    std::fs::write(folder.join("a.txt"), "a").unwrap();
    let (window, shell) = open(&bench, cx);
    cx.update(|cx| cx.set_global(DryOpen::default()));
    settle(window, &shell, cx);
    go(window, &shell, cx, |window, cx| window.click(format!("node-{node}"), cx));
    // The notes: one entry by its date; a second added with ⌘Return.
    go(window, &shell, cx, |window, cx| {
        let first = window.find("note-entry-0").label().unwrap_or_default().to_string();
        assert!(first.contains(" · Πρώτη **σημείωση**"), "{first}");
        window.click("note", cx);
        window.input("Δεύτερη", cx);
        window.press("cmd-enter", cx);
    });
    go(window, &shell, cx, |window, _| assert!(window.find("note-entry-1").label().is_some_and(|said| said.ends_with("Δεύτερη"))));
    cx.update(|cx| assert_eq!(shell.read(cx).note_text(cx), ""));
    // A double click opens a file in its program, and opens a conversation.
    go(window, &shell, cx, |window, cx| window.click("tab-files", cx));
    // As the system gives it: a click, then the same click counted twice.
    go(window, &shell, cx, |window, cx| {
        window.click("file-0", cx);
        window.double_click("file-0", cx);
    });
    let opened = cx.update(|cx| cx.global::<DryOpen>().0.lock().unwrap().pop());
    assert!(matches!(&opened, Some(Open::File(path)) if path.ends_with("a.txt")), "{opened:?}");
    go(window, &shell, cx, |window, cx| window.click("tab-emails", cx));
    go(window, &shell, cx, |window, cx| {
        assert!(window.find("conversation-0").label().is_some_and(|said| said.ends_with("closed")));
        window.click("conversation-0", cx);
        window.double_click("conversation-0", cx);
    });
    go(window, &shell, cx, |window, _| assert!(window.find("conversation-0").label().is_some_and(|said| said.ends_with("open"))));
}

#[gpui_kit::test]
fn a_row_asked_for_from_elsewhere_is_scrolled_into_view(cx: &mut TestAppContext) {
    let bench = Bench::new("sweep-scroll");
    bench.run(&["init"]);
    let node = bench.node("/", "Case", "project");
    let folder = PathBuf::from(bench.run(&["node", "show", &format!("@{node}")])["folder"].as_str().unwrap());
    for n in 0..80 {
        std::fs::write(folder.join(format!("f{n:02}.txt")), "x").unwrap();
    }
    let (window, shell) = open(&bench, cx);
    settle(window, &shell, cx);
    go(window, &shell, cx, |window, cx| window.click(format!("node-{node}"), cx));
    let last = cx.update(|cx| shell.read(cx).model().view().files.iter().find(|file| file.path == "f79.txt").map(|file| file.file.clone()).unwrap());
    cx.update(|cx| shell.read(cx).model().show_in_files(&last));
    for _ in 0..4 {
        go(window, &shell, cx, |_, _| {});
    }
    let at = cx.update(|cx| shell.read(cx).listed().iter().position(|key| key == &last).unwrap());
    let seen = cx.update_window(window.into(), |_, window, _| (window.find(format!("file-{at}")).bounds(), window.bounds().size.height)).unwrap();
    assert!(seen.0.bottom() <= seen.1 && seen.0.top() >= px(0.), "{seen:?}");
    cx.update(|cx| assert_eq!(shell.read(cx).chosen(), std::slice::from_ref(&last)));
}

#[gpui_kit::test]
fn a_row_asked_for_that_is_never_drawn_is_given_up(cx: &mut TestAppContext) {
    let bench = Bench::new("sweep-reveal-gone");
    bench.run(&["init"]);
    let node = bench.node("/", "Case", "project");
    let folder = PathBuf::from(bench.run(&["node", "show", &format!("@{node}")])["folder"].as_str().unwrap());
    std::fs::write(folder.join("a.txt"), "x").unwrap();
    let (window, shell) = open(&bench, cx);
    settle(window, &shell, cx);
    go(window, &shell, cx, |window, cx| window.click(format!("node-{node}"), cx));
    let file = cx.update(|cx| shell.read(cx).model().view().files[0].file.clone());
    cx.update(|cx| shell.read(cx).model().show_in_files(&file));
    go(window, &shell, cx, |_, _| {});
    // Left at once for another tab: the row is not drawn there.
    go(window, &shell, cx, |window, cx| window.click("tab-notes", cx));
    for _ in 0..15 {
        cx.update_window(window.into(), |_, window, cx| window.render_frame(cx)).unwrap();
        settle(window, &shell, cx);
    }
    cx.update(|cx| assert!(!shell.read(cx).revealing(), "given up"));
}

#[gpui_kit::test]
fn the_acts_that_start_other_programs_start_what_they_should(cx: &mut TestAppContext) {
    use worktrail_gpui::shell::DryOpen;
    use worktrail_view::workspace::Open;
    let bench = Bench::new("sweep-programs");
    bench.run(&["init"]);
    let node = bench.node("/", "Case", "project");
    bench.run(&["email", "add", &format!("@{node}"), "m1"]);
    bench.run(&["email", "add", &format!("@{node}"), "m2"]);
    let folder = PathBuf::from(bench.run(&["node", "show", &format!("@{node}")])["folder"].as_str().unwrap());
    std::fs::create_dir_all(folder.join("Sub")).unwrap();
    recording(&bench, "recording-2026-11-10-10-00");
    bench.run(&["meeting", "link", &format!("@{node}"), "recording-2026-11-10-10-00"]);
    // Stand-ins for cmux and untype studio: each writes down what it was asked, and does nothing else.
    let log = bench.base.join("programs.log");
    let stand_in = bench.base.join("stand-in.sh");
    std::fs::write(&stand_in, format!("#!/bin/sh\necho \"$(basename \"$0\") $*\" >> '{}'\necho 'OK workspace:1'\n", log.display())).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&stand_in, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    let stand_in = stand_in.to_string_lossy().into_owned();
    for (key, value) in [("WORKTRAIL_CMUX_COMMAND", stand_in.as_str()), ("WORKTRAIL_STUDIO_COMMAND", stand_in.as_str()), ("WORKTRAIL_CLAUDE_TERMINAL", "cmux"), ("WORKTRAIL_CLAUDE_COMMAND", "claude")] {
        bench.run(&["config", "set", key, value]);
    }
    // An invitation with a Teams block in the second email's text.
    let body = std::fs::read_dir(folder.join("_emails")).unwrap().map(|entry| entry.unwrap().path()).find(|path| path.to_string_lossy().contains("604b99d1a0")).unwrap().join("body.md");
    std::fs::write(&body, "# RE\n\n---\n\nΠρόσκληση.\n\n________________________________________________________________________________\nΣύσκεψη Microsoft Teams\nΣυμμετοχή: https://teams.microsoft.com/meet/386?p=nd<https://teams.microsoft.com/meet/386?p=nd>\nΑναγνωριστικό σύσκεψης: 123 456 789\n________________________________\n").unwrap();
    let (window, shell) = open(&bench, cx);
    cx.update(|cx| cx.set_global(DryOpen::default()));
    settle(window, &shell, cx);
    let logged = || std::fs::read_to_string(&log).unwrap_or_default();
    let opened = |cx: &mut TestAppContext| cx.update(|cx| cx.global::<DryOpen>().0.lock().unwrap().pop());
    go(window, &shell, cx, |window, cx| window.click(format!("node-{node}"), cx));
    // Claude Code, from the Node menu and from the node's own menu: cmux asked for a workspace in the node's folder.
    go(window, &shell, cx, |window, cx| window.dispatch_action(Box::new(worktrail_gpui::keys::Operate::of(ShortcutAction::OpenClaude)), cx));
    go(window, &shell, cx, |window, cx| window.dispatch_action(Box::new(NodeDo { id: node.clone().into(), what: "claude".into() }), cx));
    let said = logged();
    assert_eq!(said.matches("new-workspace --name Case --cwd").count(), 2, "{said}");
    assert!(said.contains("--command claude"), "{said}");
    // cmux on a folder of Files: the program the setting names, on that folder.
    go(window, &shell, cx, |window, cx| window.click("tab-files", cx));
    let sub = cx.update(|cx| shell.read(cx).model().view().files.iter().find(|file| file.path == "Sub").map(|file| file.file.clone()).unwrap());
    go(window, &shell, cx, |window, cx| window.dispatch_action(row("file", &sub, "cmux"), cx));
    assert_eq!(opened(cx), Some(Open::Program { command: stand_in.clone(), arguments: vec![sub.clone()] }));
    // untype studio on a linked recording.
    go(window, &shell, cx, |window, cx| window.click("tab-meetings", cx));
    let meeting = cx.update(|cx| shell.read(cx).listed()[0].clone());
    go(window, &shell, cx, |window, cx| window.dispatch_action(row("meeting", &meeting, "studio"), cx));
    assert!(logged().lines().any(|line| line.contains("recording-2026-11-10-10-00")), "{}", logged());
    // An email's "Open in Outlook", and the meeting's "Join": their web addresses, nothing else.
    go(window, &shell, cx, |window, cx| window.click("tab-emails", cx));
    go(window, &shell, cx, |window, cx| window.click("conversation-0-toggle", cx));
    let at = cx.update(|cx| shell.read(cx).model().view().emails.iter().position(|email| email.key == "604b99d1a0").unwrap());
    go(window, &shell, cx, |window, cx| window.click(format!("email-{at}"), cx));
    go(window, &shell, cx, |window, cx| window.click("email-outlook", cx));
    assert_eq!(opened(cx), Some(Open::Link("https://example.com/m2".into())));
    go(window, &shell, cx, |window, cx| window.click("meeting-join", cx));
    assert_eq!(opened(cx), Some(Open::Link("https://teams.microsoft.com/meet/386?p=nd".into())));
}

#[gpui_kit::test]
fn copy_and_paste_on_the_lists(cx: &mut TestAppContext) {
    use gpui_kit::ClipboardItem;
    let bench = Bench::new("sweep-paste");
    bench.run(&["init"]);
    let node = bench.node("/", "Case", "project");
    let folder = PathBuf::from(bench.run(&["node", "show", &format!("@{node}")])["folder"].as_str().unwrap());
    std::fs::create_dir_all(folder.join("Sub")).unwrap();
    std::fs::write(folder.join("a.txt"), "a").unwrap();
    let (window, shell) = open(&bench, cx);
    settle(window, &shell, cx);
    go(window, &shell, cx, |window, cx| window.click(format!("node-{node}"), cx));
    go(window, &shell, cx, |window, cx| window.click("tab-files", cx));
    let at = |path: &str, cx: &mut TestAppContext| cx.update(|cx| shell.read(cx).model().view().files.iter().position(|file| file.path == path).unwrap());
    // ⌘C on a chosen file: its full path; as Edit ▸ Copy does.
    let a = at("a.txt", cx);
    go(window, &shell, cx, |window, cx| {
        window.click(format!("file-{a}"), cx);
        window.press("cmd-c", cx);
    });
    assert_eq!(cx.read_from_clipboard().and_then(|item| item.text()), Some(folder.join("a.txt").to_string_lossy().into_owned()));
    // ⌘V with text on the clipboard: a text file at the top of the node; "Paste into" a folder puts it there.
    cx.write_to_clipboard(ClipboardItem::new_string("κείμενο".into()));
    go(window, &shell, cx, |window, cx| {
        window.click(format!("file-{a}"), cx);
        window.dispatch_action(Box::new(worktrail_gpui::lists::ListPaste), cx);
    });
    let pasted = |dir: &std::path::Path| std::fs::read_dir(dir).unwrap().filter_map(|entry| entry.ok()).filter(|entry| entry.file_name().to_string_lossy().starts_with("Pasted text")).count();
    assert_eq!(pasted(&folder), 1);
    let sub = cx.update(|cx| shell.read(cx).model().view().files.iter().find(|file| file.path == "Sub").map(|file| file.file.clone()).unwrap());
    go(window, &shell, cx, |window, cx| window.dispatch_action(row("file", &sub, "paste"), cx));
    assert_eq!(pasted(&folder.join("Sub")), 1);
    // Documents: ⌘V puts it among the documents.
    go(window, &shell, cx, |window, cx| window.click("tab-documents", cx));
    go(window, &shell, cx, |window, cx| {
        window.click("tab-documents", cx);
        window.press("cmd-v", cx);
    });
    assert_eq!(pasted(&folder.join("_documents")), 1);
}

#[gpui_kit::test]
fn a_sheets_yes_is_off_until_it_can_do_something(cx: &mut TestAppContext) {
    let bench = Bench::new("sweep-can-act");
    bench.run(&["init"]);
    let top = bench.node("/", "Top", "folder");
    let node = bench.node("Top", "Case", "project");
    let folder = PathBuf::from(bench.run(&["node", "show", &format!("@{node}")])["folder"].as_str().unwrap());
    std::fs::write(folder.join("a.txt"), "a").unwrap();
    bench.run(&["annotate", &format!("@{node}"), "a.txt", "μια σημείωση"]);
    let (window, shell) = open(&bench, cx);
    settle(window, &shell, cx);
    let off = |window: &mut gpui_kit::Window| window.find("form-yes").disabled() == Some(true);
    go(window, &shell, cx, |window, cx| window.click(format!("node-{node}"), cx));
    // Rename: off while the title is the same.
    go(window, &shell, cx, |window, cx| window.dispatch_action(Box::new(NodeDo { id: node.clone().into(), what: "rename".into() }), cx));
    go(window, &shell, cx, |window, cx| {
        assert!(off(window));
        window.press("enter", cx);
    });
    go(window, &shell, cx, |window, cx| {
        assert!(window.try_find("form-title").is_some(), "Return did nothing");
        window.press("escape", cx);
    });
    // New node: off while it has no title; "Create".
    go(window, &shell, cx, |window, cx| window.dispatch_action(Box::new(worktrail_gpui::keys::Operate::of(ShortcutAction::NewNode)), cx));
    go(window, &shell, cx, |window, cx| {
        assert_eq!(window.find("form-title").label(), Some("New node in “Case”"));
        assert_eq!(window.find("form-yes").label(), Some("Create"));
        assert!(off(window));
        window.press("escape", cx);
    });
    // Move: to the top level by its switch, which leaves the list aside.
    go(window, &shell, cx, |window, cx| window.dispatch_action(Box::new(NodeDo { id: node.clone().into(), what: "move".into() }), cx));
    go(window, &shell, cx, |window, cx| {
        assert_eq!(window.find("form-title").label(), Some("Move “Case”"));
        assert!(off(window));
        window.click("form-to-top", cx);
    });
    go(window, &shell, cx, |window, cx| {
        assert_eq!(window.find("form-to-top").label(), Some("☑ To the top level, as a project collection"));
        assert!(!off(window));
        window.press("enter", cx);
    });
    let roots = cx.update(|cx| shell.read(cx).model().view().roots.iter().map(|root| root.id.clone()).collect::<Vec<_>>());
    assert!(roots.contains(&node) && roots.contains(&top), "{roots:?}");
    // A note emptied: "Remove Note".
    go(window, &shell, cx, |window, cx| window.click("tab-files", cx));
    let file = cx.update(|cx| shell.read(cx).model().view().files.iter().find(|one| one.path == "a.txt").map(|one| one.file.clone()).unwrap());
    go(window, &shell, cx, |window, cx| window.dispatch_action(row("file", &file, "note"), cx));
    go(window, &shell, cx, |window, cx| {
        assert_eq!(window.find("form-yes").label(), Some("Save"));
        window.press("cmd-a", cx);
        window.press("backspace", cx);
    });
    go(window, &shell, cx, |window, cx| {
        assert_eq!(window.find("form-yes").label(), Some("Remove Note"));
        window.press("cmd-enter", cx);
    });
    assert!(cx.update(|cx| shell.read(cx).model().view().files.iter().any(|one| one.path == "a.txt" && one.note.is_none())));
}

#[gpui_kit::test]
fn several_chosen_go_to_the_trash_after_one_question(cx: &mut TestAppContext) {
    use gpui_kit::Modifiers;
    let bench = Bench::new("sweep-trash-several");
    bench.run(&["init"]);
    let node = bench.node("/", "Case", "project");
    bench.run(&["email", "add", &format!("@{node}"), "m1"]);
    let folder = PathBuf::from(bench.run(&["node", "show", &format!("@{node}")])["folder"].as_str().unwrap());
    std::fs::write(folder.join("a.txt"), "a").unwrap();
    std::fs::write(folder.join("b.txt"), "b").unwrap();
    let (window, shell) = open(&bench, cx);
    settle(window, &shell, cx);
    let command = Modifiers { platform: true, ..Default::default() };
    go(window, &shell, cx, |window, cx| window.click(format!("node-{node}"), cx));
    go(window, &shell, cx, |window, cx| window.click("tab-files", cx));
    let at = |path: &str, cx: &mut TestAppContext| cx.update(|cx| shell.read(cx).model().view().files.iter().position(|one| one.path == path).unwrap());
    let (a, b) = (at("a.txt", cx), at("b.txt", cx));
    go(window, &shell, cx, |window, cx| {
        window.click(format!("file-{a}"), cx);
        window.click_with_modifiers(format!("file-{b}"), command, cx);
        window.press("cmd-backspace", cx);
    });
    go(window, &shell, cx, |window, cx| {
        assert_eq!(window.find("confirmation-title").label(), Some("Move 2 files and folders to the trash?"));
        window.press("escape", cx);
    });
    assert!(folder.join("a.txt").exists() && folder.join("b.txt").exists());
    go(window, &shell, cx, |window, cx| window.press("cmd-backspace", cx));
    go(window, &shell, cx, |window, cx| window.press("enter", cx));
    assert!(!folder.join("a.txt").exists() && !folder.join("b.txt").exists());
    // Two attachments: one question for both.
    go(window, &shell, cx, |window, cx| window.click("tab-attachments", cx));
    let files: Vec<String> = cx.update(|cx| shell.read(cx).model().view().attachments.iter().map(|one| one.file.clone()).collect());
    assert_eq!(files.len(), 2);
    let rows: Vec<String> = cx.update(|cx| shell.read(cx).listed());
    let ix = |file: &str| rows.iter().position(|key| key == file).unwrap();
    let (first, second) = (ix(&files[0]), ix(&files[1]));
    let _ = (first, second);
    go(window, &shell, cx, |window, cx| {
        window.click(format!("attachment-{}", 0), cx);
        window.click_with_modifiers(format!("attachment-{}", 1), command, cx);
    });
    go(window, &shell, cx, |window, cx| window.dispatch_action(row("attachment", &files[0], "trash"), cx));
    go(window, &shell, cx, |window, cx| {
        let title = window.find("confirmation-title").label().unwrap_or_default().to_string();
        assert!(title.contains('2'), "{title}");
        window.press("escape", cx);
    });
}

#[gpui_kit::test]
fn the_changes_panel_steps_pairs_and_says_when_nothing_changed(cx: &mut TestAppContext) {
    let bench = Bench::new("sweep-changes");
    bench.run(&["init"]);
    let node = bench.node("/", "Case", "project");
    let folder = PathBuf::from(bench.run(&["node", "show", &format!("@{node}")])["folder"].as_str().unwrap());
    std::fs::create_dir_all(folder.join("_documents")).unwrap();
    std::fs::write(folder.join("_documents/v1.md"), "# Plan\n\nThe first part stays.\n\n## Money\n\nIt costs one hundred.\n\n## Old\n\nThis part goes away.\n").unwrap();
    std::fs::write(folder.join("_documents/v2.md"), "# Plan\n\nThe first part stays.\n\n## Money\n\nIt costs two hundred.\n\n## New\n\nA part that is new.\n").unwrap();
    std::fs::write(folder.join("_documents/s1.md"), "# Same\n\nWords.\n").unwrap();
    std::fs::write(folder.join("_documents/s2.md"), "# Same\n\nWords.\n").unwrap();
    bench.run(&["doc", "version", "link", &format!("@{node}"), "v1.md", "v2.md"]);
    bench.run(&["doc", "version", "link", &format!("@{node}"), "s1.md", "s2.md"]);
    let (window, shell) = open(&bench, cx);
    settle(window, &shell, cx);
    go(window, &shell, cx, |window, cx| window.click(format!("node-{node}"), cx));
    go(window, &shell, cx, |window, cx| window.click("tab-documents", cx));
    let at = |name: &str, cx: &mut TestAppContext| cx.update(|cx| shell.read(cx).model().view().documents.iter().position(|one| one.name == name).unwrap());
    let v2 = at("v2.md", cx);
    go(window, &shell, cx, |window, cx| window.click(format!("document-{v2}"), cx));
    go(window, &shell, cx, |window, cx| window.click("changes-toggle", cx));
    cx.executor().advance_clock(std::time::Duration::from_millis(400));
    go(window, &shell, cx, |_, _| {});
    // Its steps: › and ‹ walk them.
    let place = |window: &mut gpui_kit::Window| window.find("changes-at").label().unwrap_or_default().to_string();
    go(window, &shell, cx, |window, cx| {
        let first = place(window);
        assert!(first.starts_with("1 of "), "{first}");
        window.click("changes-next", cx);
    });
    go(window, &shell, cx, |window, cx| {
        assert!(place(window).starts_with("2 of "), "{}", place(window));
        window.click("changes-prev", cx);
    });
    go(window, &shell, cx, |window, _| assert!(place(window).starts_with("1 of ")));
    // A part of this version against a part removed: ⌘-click the removed one, then "Show … Alone" back.
    let gone = cx.update_window(window.into(), |_, window, _| (1..10).find(|n| window.try_find(format!("mark-gone-{n}")).is_some())).unwrap().expect("a part was removed");
    let changed = cx.update_window(window.into(), |_, window, _| (1..10).find(|n| window.try_find(format!("mark-{n}")).and_then(|mark| mark.label().map(|label| label.contains("changed"))).unwrap_or(false))).unwrap().expect("a part changed");
    go(window, &shell, cx, |window, cx| window.click(format!("mark-{changed}"), cx));
    go(window, &shell, cx, |window, cx| window.click_with_modifiers(format!("mark-gone-{gone}"), gpui_kit::Modifiers { platform: true, ..Default::default() }, cx));
    go(window, &shell, cx, |_, _| {});
    go(window, &shell, cx, |window, _| {
        let detail = window.find("changes-detail").label().unwrap_or_default().to_string();
        assert!(detail.contains("goes away") || detail.contains("[-"), "{detail}");
    });
    let file = cx.update(|cx| shell.read(cx).model().view().documents[v2].file.clone());
    go(window, &shell, cx, |window, cx| window.dispatch_action(row("document", &file, "alone"), cx));
    go(window, &shell, cx, |_, _| {});
    // "Compare With" a removed part, from the menu's item.
    go(window, &shell, cx, |window, cx| window.dispatch_action(row("document", &file, &format!("pair:{changed}:{gone}")), cx));
    go(window, &shell, cx, |_, _| {});
    go(window, &shell, cx, |window, _| assert!(window.find("changes-compare").label().is_some()));
    // Versions that say the same words: said so.
    let s2 = at("s2.md", cx);
    go(window, &shell, cx, |window, cx| window.click(format!("document-{s2}"), cx));
    go(window, &shell, cx, |window, cx| {
        if window.try_find("changes-head").is_none() {
            window.click("changes-toggle", cx);
        }
    });
    cx.executor().advance_clock(std::time::Duration::from_millis(400));
    go(window, &shell, cx, |_, _| {});
    go(window, &shell, cx, |window, _| assert!(window.find("changes-same").label().is_some_and(|said| said.starts_with("Every ")), "{:?}", window.try_find("changes-same").map(|one| one.label().map(str::to_string))));
}

#[gpui_kit::test]
fn the_changes_of_a_word_document_have_text_and_pages(cx: &mut TestAppContext) {
    let bench = Bench::new("sweep-changes-paged");
    bench.run(&["init"]);
    let node = bench.node("/", "Case", "project");
    std::fs::write(bench.base.join("a.md"), "# Plan\n\nOne hundred.\n").unwrap();
    std::fs::write(bench.base.join("b.md"), "# Plan\n\nTwo hundred.\n").unwrap();
    bench.run(&["doc", "make", &format!("@{node}"), "w1.docx", &bench.base.join("a.md").to_string_lossy()]);
    bench.run(&["doc", "make", &format!("@{node}"), "w2.docx", &bench.base.join("b.md").to_string_lossy()]);
    bench.run(&["doc", "version", "link", &format!("@{node}"), "w1.docx", "w2.docx"]);
    let (window, shell) = open(&bench, cx);
    settle(window, &shell, cx);
    go(window, &shell, cx, |window, cx| window.click(format!("node-{node}"), cx));
    go(window, &shell, cx, |window, cx| window.click("tab-documents", cx));
    let w2 = cx.update(|cx| shell.read(cx).model().view().documents.iter().position(|one| one.name == "w2.docx").unwrap());
    go(window, &shell, cx, |window, cx| window.click(format!("document-{w2}"), cx));
    // Without LibreOffice (not on this machine) a Word file's parts cannot be read: the panel says why.
    go(window, &shell, cx, |window, cx| window.click("changes-toggle", cx));
    cx.executor().advance_clock(std::time::Duration::from_millis(400));
    go(window, &shell, cx, |_, _| {});
    go(window, &shell, cx, |window, _| {
        let said = window.find("changes-not-compared").label().unwrap_or_default().to_string();
        assert!(said.starts_with("Not compared: ") && said.contains("w2.docx"), "{said}");
    });
}

#[gpui_kit::test]
fn a_conversation_is_read_whole_and_a_message_chosen_is_brought_into_it(cx: &mut TestAppContext) {
    let bench = Bench::new("sweep-reader");
    bench.run(&["init"]);
    let node = bench.node("/", "Mail", "project");
    bench.run(&["email", "add", &format!("@{node}"), "m1"]);
    bench.run(&["email", "add", &format!("@{node}"), "m2"]);
    let (window, shell) = open(&bench, cx);
    settle(window, &shell, cx);
    go(window, &shell, cx, |window, cx| window.click(format!("node-{node}"), cx));
    go(window, &shell, cx, |window, cx| window.click("tab-emails", cx));
    // The conversation chosen: both messages open, each with its text.
    go(window, &shell, cx, |window, cx| window.click("conversation-0", cx));
    go(window, &shell, cx, |_, _| {});
    go(window, &shell, cx, |window, cx| {
        for ix in 0..2usize {
            assert!(window.find(("conversation-message", ix)).label().is_some_and(|said| said.ends_with("· open")), "{ix}");
            assert!(window.try_find(format!("email-text-{ix}")).is_some(), "the text of message {ix}");
        }
        // Its head closes it.
        window.click(("conversation-message", 1usize), cx);
    });
    go(window, &shell, cx, |window, _| {
        assert!(window.find(("conversation-message", 1usize)).label().is_some_and(|said| said.ends_with("· closed")));
        assert!(window.try_find("email-text-1").is_none());
    });
    // A message chosen in the list: the conversation, this message open with its card, the other closed.
    go(window, &shell, cx, |window, cx| window.click("conversation-0-toggle", cx));
    let older = cx.update(|cx| {
        let emails = shell.read(cx).model().view().emails.clone();
        emails.iter().position(|email| email.key == "478e6fdafe").unwrap()
    });
    go(window, &shell, cx, |window, cx| window.click(format!("email-{older}"), cx));
    go(window, &shell, cx, |_, _| {});
    go(window, &shell, cx, |window, _| {
        assert!(window.try_find("email-card").is_some(), "the chosen message's card");
        assert!(window.try_find("email-text").is_some(), "its text, with plain ids");
        let open: Vec<bool> = (0..2usize).map(|ix| window.find(("conversation-message", ix)).label().is_some_and(|said| said.ends_with("· open"))).collect();
        assert_eq!(open.iter().filter(|one| **one).count(), 1, "{open:?}");
    });
    // The reader's order button turns the messages round, the chosen one still open; its "Clean Disclaimers…" asks
    // about the whole conversation.
    let first = |window: &mut gpui_kit::Window| window.find(("conversation-message", 0usize)).label().map(str::to_string).unwrap_or_default();
    let mut before = String::new();
    go(window, &shell, cx, |window, cx| {
        before = first(window);
        window.click("conversation-order", cx);
    });
    go(window, &shell, cx, |window, cx| {
        assert_ne!(first(window), before);
        assert!(window.try_find("email-card").is_some());
        window.click("conversation-clean", cx);
    });
    go(window, &shell, cx, |_, _| {});
    go(window, &shell, cx, |window, cx| {
        assert_eq!(window.find("form-title").label(), Some("No disclaimers found"));
        window.press("escape", cx);
    });
}

#[gpui_kit::test]
fn the_documents_items_that_were_left(cx: &mut TestAppContext) {
    use gpui_kit::Modifiers;
    let bench = Bench::new("sweep-documents");
    bench.run(&["init"]);
    let node = bench.node("/", "Case", "project");
    bench.run(&["email", "add", &format!("@{node}"), "m1"]);
    let folder = PathBuf::from(bench.run(&["node", "show", &format!("@{node}")])["folder"].as_str().unwrap());
    std::fs::create_dir_all(folder.join("_documents/Φάκελος")).unwrap();
    std::fs::write(folder.join("_documents/a.txt"), "a").unwrap();
    std::fs::write(folder.join("_documents/b.txt"), "b").unwrap();
    // An attachment marked as a document.
    let attachment = bench.run(&["attachment", "list", &format!("@{node}")]).as_array().unwrap().iter().find(|one| one["name"] == "offer.pdf").unwrap()["file"].as_str().unwrap().to_string();
    bench.run(&["attachment", "mark", &format!("@{node}"), &attachment, "--as", "document"]);
    let (window, shell) = open(&bench, cx);
    settle(window, &shell, cx);
    go(window, &shell, cx, |window, cx| window.click(format!("node-{node}"), cx));
    go(window, &shell, cx, |window, cx| window.click("tab-documents", cx));
    let documents = |cx: &mut TestAppContext| cx.update(|cx| shell.read(cx).model().view().documents.clone());
    let file = |name: &str, cx: &mut TestAppContext| documents(cx).into_iter().find(|one| one.name == name).map(|one| one.file).unwrap();
    // A folder's "New Folder Inside…".
    go(window, &shell, cx, |window, cx| window.dispatch_action(row("folder", "Φάκελος", "new"), cx));
    go(window, &shell, cx, |window, cx| {
        assert!(window.find("form-title").label().is_some_and(|title| title.contains("Φάκελος")), "{:?}", window.find("form-title").label());
        window.input("Μέσα", cx);
        window.press("enter", cx);
    });
    assert!(folder.join("_documents/Φάκελος/Μέσα").is_dir());
    // The attachment's "Show Attachment" goes to Attachments, chosen; "Not a Document" takes the mark away.
    let offer = file("offer.pdf", cx);
    go(window, &shell, cx, |window, cx| window.dispatch_action(row("document", &offer, "source"), cx));
    cx.update(|cx| {
        assert_eq!(shell.read(cx).model().view().tab, DetailTab::Attachments);
        assert_eq!(shell.read(cx).chosen(), std::slice::from_ref(&attachment));
    });
    go(window, &shell, cx, |window, cx| window.click("tab-documents", cx));
    go(window, &shell, cx, |window, cx| window.dispatch_action(row("document", &offer, "unmark"), cx));
    assert!(documents(cx).iter().all(|one| one.name != "offer.pdf"));
    // Versions: "This Is the Version Before" another.
    let (a, b) = (file("a.txt", cx), file("b.txt", cx));
    go(window, &shell, cx, |window, cx| window.dispatch_action(row("document", &a, &format!("before:{b}")), cx));
    let line = documents(cx).into_iter().find(|one| one.name == "b.txt").and_then(|one| one.version).map(|version| (version.number, version.of));
    assert_eq!(line, Some((2, 2)), "a.txt before b.txt");
    // Sort by date: newest first, then the same item again turns it round.
    go(window, &shell, cx, |window, cx| window.dispatch_action(row("bar", "", "sort-date"), cx));
    go(window, &shell, cx, |window, cx| window.dispatch_action(row("bar", "", "sort-date"), cx));
    go(window, &shell, cx, |window, _| assert_eq!(window.find("documents-sort").label(), Some("Sort: Oldest First")));
    // Two chosen: "Send by Email…" with both ticked to begin with.
    let at = |name: &str, cx: &mut TestAppContext| cx.update(|cx| shell.read(cx).model().view().documents.iter().position(|one| one.name == name).unwrap());
    let (ia, ib) = (at("a.txt", cx), at("b.txt", cx));
    go(window, &shell, cx, |window, cx| {
        window.click(format!("document-{ia}"), cx);
        window.click_with_modifiers(format!("document-{ib}"), Modifiers { platform: true, ..Default::default() }, cx);
    });
    go(window, &shell, cx, |window, cx| window.click("pane-mail", cx));
    go(window, &shell, cx, |window, cx| {
        let ticked: Vec<bool> = (0..3).filter_map(|ix| window.try_find(format!("mail-doc-{ix}")).and_then(|row| row.label().map(|label| label.ends_with("· ticked")))).collect();
        assert_eq!(ticked.iter().filter(|one| **one).count(), 2, "{ticked:?}");
        window.press("escape", cx);
    });
    // "Move 2 Documents to Trash…" of the pane: asks.
    go(window, &shell, cx, |window, cx| window.click("pane-trash", cx));
    go(window, &shell, cx, |window, cx| {
        assert!(window.find("confirmation-title").label().is_some_and(|title| title.contains('2')));
        window.press("escape", cx);
    });
    // The document line's "Show in Files" of a file of the node's folder.
    std::fs::write(folder.join("own.txt"), "o").unwrap();
    bench.run(&["file", "mark", &format!("@{node}"), "own.txt", "--as", "document"]);
    go(window, &shell, cx, |window, cx| window.dispatch_action(Box::new(worktrail_gpui::keys::Operate::of(ShortcutAction::Refresh)), cx));
    let own = at("own.txt", cx);
    go(window, &shell, cx, |window, cx| window.click(format!("document-{own}"), cx));
    go(window, &shell, cx, |window, cx| window.click("doc-source", cx));
    cx.update(|cx| assert_eq!(shell.read(cx).model().view().tab, DetailTab::Files));
}

#[gpui_kit::test]
fn marks_links_empty_lists_and_a_new_document_chosen(cx: &mut TestAppContext) {
    use worktrail_gpui::shell::DryOpen;
    use worktrail_view::workspace::Open;
    let bench = Bench::new("sweep-marks");
    bench.run(&["init"]);
    let node = bench.node("/", "Case", "project");
    let empty = bench.node("/", "Empty", "project");
    bench.run(&["email", "add", &format!("@{node}"), "m1", "--note", "σημείωση"]);
    bench.run(&["email", "add", &format!("@{node}"), "m2"]);
    let folder = PathBuf::from(bench.run(&["node", "show", &format!("@{node}")])["folder"].as_str().unwrap());
    std::fs::create_dir_all(folder.join("Sub")).unwrap();
    std::fs::write(folder.join("Sub/in.txt"), "x").unwrap();
    bench.run(&["file", "hide", &format!("@{node}"), "Sub"]);
    let attachment = bench.run(&["attachment", "list", &format!("@{node}")]).as_array().unwrap().iter().find(|one| one["name"] == "offer.pdf").unwrap()["file"].as_str().unwrap().to_string();
    bench.run(&["attachment", "mark", &format!("@{node}"), &attachment, "--as", "document"]);
    let (window, shell) = open(&bench, cx);
    cx.update(|cx| cx.set_global(DryOpen::default()));
    settle(window, &shell, cx);
    // Empty lists say so.
    go(window, &shell, cx, |window, cx| window.click(format!("node-{empty}"), cx));
    go(window, &shell, cx, |window, cx| window.click("tab-emails", cx));
    go(window, &shell, cx, |window, _| assert_eq!(window.find("emails-none").label(), Some("No emails saved")));
    go(window, &shell, cx, |window, cx| window.click("tab-files", cx));
    go(window, &shell, cx, |window, _| assert_eq!(window.find("files-none").label(), Some("No files")));
    // A node whose files are all hidden: said, with "Show Hidden".
    go(window, &shell, cx, |window, cx| window.click(format!("node-{node}"), cx));
    go(window, &shell, cx, |window, _| assert!(window.try_find("files-all-hidden").is_some()));
    // A file hidden with its folder says so in its menu (shown with hidden ones).
    go(window, &shell, cx, |window, cx| window.dispatch_action(row("bar", "", "show-hidden"), cx));
    let inner = cx.update(|cx| shell.read(cx).model().view().files.iter().find(|one| one.path == "Sub/in.txt").map(|one| one.file.clone()).unwrap());
    go(window, &shell, cx, |window, cx| window.dispatch_action(row("file", &inner, "nothing"), cx));
    // Emails: the marks as icons (a note, an invitation, attachments).
    go(window, &shell, cx, |window, cx| window.click("tab-emails", cx));
    go(window, &shell, cx, |window, cx| window.click("conversation-0-toggle", cx));
    let marks = |window: &mut gpui_kit::Window, row: &str| (0..4).filter_map(|n| window.try_find(format!("{row}-badge-{n}")).and_then(|badge| badge.label().map(str::to_string))).collect::<Vec<_>>();
    let (with_note, invitation) = cx.update(|cx| {
        let emails = shell.read(cx).model().view().emails.clone();
        (emails.iter().position(|email| email.key == "478e6fdafe").unwrap(), emails.iter().position(|email| email.key == "604b99d1a0").unwrap())
    });
    go(window, &shell, cx, |window, _| {
        assert_eq!(marks(window, &format!("email-{with_note}")), ["a note", "attachments"]);
        assert_eq!(marks(window, &format!("email-{invitation}")), ["an invitation"]);
    });
    // Attachments: the document mark; the email's subject goes to the email; Return opens the file.
    go(window, &shell, cx, |window, cx| window.click("tab-attachments", cx));
    let at = cx.update(|cx| shell.read(cx).model().view().attachments.iter().position(|one| one.file == attachment).unwrap());
    go(window, &shell, cx, |window, cx| {
        assert_eq!(marks(window, &format!("attachment-{at}")), ["a document"]);
        window.click(format!("attachment-{at}"), cx);
        window.press("enter", cx);
    });
    assert_eq!(cx.update(|cx| cx.global::<DryOpen>().0.lock().unwrap().pop()), Some(Open::File(attachment.clone())));
    go(window, &shell, cx, |window, cx| {
        let (link, row) = (window.find(format!("attachment-{at}-link")).bounds(), window.find(format!("attachment-{at}")).bounds());
        assert!(link.right() <= row.right(), "inside its row: {link:?} {row:?}");
        window.click(format!("attachment-{at}-link"), cx)
    });
    cx.update(|cx| assert_eq!(shell.read(cx).model().view().tab, DetailTab::Emails));
    // A Word document made: chosen among the documents and opened.
    go(window, &shell, cx, |window, cx| window.click("tab-documents", cx));
    go(window, &shell, cx, |window, cx| window.dispatch_action(row("bar", "", "new-word"), cx));
    go(window, &shell, cx, |window, cx| {
        window.input("Πρόταση", cx);
        window.press("enter", cx);
    });
    go(window, &shell, cx, |_, _| {});
    let made = cx.update(|cx| shell.read(cx).model().view().documents.iter().find(|one| one.name == "Πρόταση.docx").map(|one| one.file.clone()).unwrap());
    cx.update(|cx| assert_eq!(shell.read(cx).chosen(), std::slice::from_ref(&made)));
    assert_eq!(cx.update(|cx| cx.global::<DryOpen>().0.lock().unwrap().pop()), Some(Open::File(made.clone())));
}

#[gpui_kit::test]
fn references_are_listed_in_two_sections_and_one_is_taken_away_by_its_minus(cx: &mut TestAppContext) {
    let bench = Bench::new("sweep-references");
    bench.run(&["init"]);
    let one = bench.node("/", "One", "project");
    let two = bench.node("/", "Two", "project");
    let lone = bench.node("/", "Lone", "project");
    bench.run(&["ref", "add", &format!("@{one}"), &format!("@{two}")]);
    let (window, shell) = open(&bench, cx);
    settle(window, &shell, cx);
    go(window, &shell, cx, |window, cx| window.click(format!("node-{lone}"), cx));
    go(window, &shell, cx, |window, cx| window.click("tab-references", cx));
    go(window, &shell, cx, |window, _| assert!(window.try_find("add-reference").is_some() && window.try_find("reference-to-0").is_none()));
    go(window, &shell, cx, |window, cx| window.click(format!("node-{two}"), cx));
    go(window, &shell, cx, |window, _| {
        assert_eq!(window.find("reference-from-0").label(), Some("← One"));
        assert!(window.try_find("reference-to-0-remove").is_none(), "only what it refers to can be taken away here");
    });
    go(window, &shell, cx, |window, cx| window.click(format!("node-{one}"), cx));
    go(window, &shell, cx, |window, cx| {
        assert_eq!(window.find("reference-to-0").label(), Some("→ Two"));
        window.click("reference-to-0-remove", cx);
    });
    go(window, &shell, cx, |window, cx| {
        if window.try_find("confirmation-title").is_some() {
            window.press("enter", cx);
        }
    });
    go(window, &shell, cx, |window, _| assert!(window.try_find("reference-to-0").is_none()));
    assert!(bench.run(&["ref", "list", &format!("@{one}")])["outgoing"].as_array().is_none_or(|all| all.is_empty()));
}

#[gpui_kit::test]
fn a_folder_is_made_where_chosen_several_files_are_marked_and_a_renamed_document_stays_chosen(cx: &mut TestAppContext) {
    let bench = Bench::new("sweep-files");
    bench.run(&["init"]);
    let node = bench.node("/", "Case", "project");
    let folder = PathBuf::from(bench.run(&["node", "show", &format!("@{node}")])["folder"].as_str().unwrap());
    std::fs::create_dir_all(folder.join("Sub")).unwrap();
    std::fs::write(folder.join("Sub/in.txt"), "x").unwrap();
    std::fs::write(folder.join("a.txt"), "a").unwrap();
    std::fs::write(folder.join("b.txt"), "b").unwrap();
    std::fs::create_dir_all(folder.join("_documents")).unwrap();
    std::fs::write(folder.join("_documents/old.txt"), "o").unwrap();
    let (window, shell) = open(&bench, cx);
    settle(window, &shell, cx);
    go(window, &shell, cx, |window, cx| window.click(format!("node-{node}"), cx));
    go(window, &shell, cx, |window, cx| window.click("tab-files", cx));
    let files = |cx: &mut TestAppContext| cx.update(|cx| shell.read(cx).model().view().files.clone());
    let at = |path: &str, cx: &mut TestAppContext| files(cx).iter().position(|one| one.path == path).unwrap();
    let key = |path: &str, cx: &mut TestAppContext| files(cx).into_iter().find(|one| one.path == path).unwrap().file;
    // A file chosen: "New Folder…" of the bar makes it beside the file, in its folder.
    let inner = at("Sub/in.txt", cx);
    go(window, &shell, cx, |window, cx| window.click(format!("file-{inner}"), cx));
    go(window, &shell, cx, |window, cx| window.dispatch_action(row("bar", "", "files-new-folder"), cx));
    go(window, &shell, cx, |window, cx| {
        window.input("Νέος", cx);
        window.press("enter", cx);
    });
    assert!(folder.join("Sub/Νέος").is_dir());
    // Two files chosen: "Mark As ▸ Document" of one marks both.
    let (ia, ib) = (at("a.txt", cx), at("b.txt", cx));
    go(window, &shell, cx, |window, cx| {
        window.click(format!("file-{ia}"), cx);
        window.click_with_modifiers(format!("file-{ib}"), gpui_kit::Modifiers { platform: true, ..Default::default() }, cx);
    });
    let a = key("a.txt", cx);
    go(window, &shell, cx, |window, cx| window.dispatch_action(row("file", &a, "mark-document"), cx));
    let marked: Vec<String> = files(cx).into_iter().filter(|one| one.marked.is_some()).map(|one| one.path).collect();
    assert_eq!(marked, ["a.txt", "b.txt"]);
    // A document renamed stays chosen under its new name.
    go(window, &shell, cx, |window, cx| window.click("tab-documents", cx));
    let old = cx.update(|cx| shell.read(cx).model().view().documents.iter().find(|one| one.name == "old.txt").unwrap().file.clone());
    let io = cx.update(|cx| shell.read(cx).model().view().documents.iter().position(|one| one.name == "old.txt").unwrap());
    go(window, &shell, cx, |window, cx| window.click(format!("document-{io}"), cx));
    go(window, &shell, cx, |window, cx| window.dispatch_action(row("document", &old, "rename"), cx));
    go(window, &shell, cx, |window, cx| {
        window.press("cmd-a", cx);
        window.input("new.txt", cx);
        window.press("enter", cx);
    });
    go(window, &shell, cx, |_, _| {});
    let renamed = cx.update(|cx| shell.read(cx).model().view().documents.iter().find(|one| one.name == "new.txt").map(|one| one.file.clone()));
    let renamed = renamed.expect("renamed");
    cx.update(|cx| assert_eq!(shell.read(cx).chosen(), std::slice::from_ref(&renamed)));
}

#[gpui_kit::test]
fn the_menu_of_an_attachment_on_the_card_adds_a_note_or_asks_to_trash(cx: &mut TestAppContext) {
    let bench = Bench::new("sweep-card-menu");
    bench.run(&["init"]);
    let node = bench.node("/", "Case", "project");
    bench.run(&["email", "add", &format!("@{node}"), "m1"]);
    let (window, shell) = open(&bench, cx);
    settle(window, &shell, cx);
    go(window, &shell, cx, |window, cx| window.click(format!("node-{node}"), cx));
    go(window, &shell, cx, |window, cx| window.click("tab-emails", cx));
    go(window, &shell, cx, |window, cx| window.click("email-0", cx));
    let menu_item = |steps: usize, window: WindowHandle<Root>, cx: &mut TestAppContext| {
        go(window, &shell, cx, |window, cx| window.right_click(("email-attachment", 0usize), cx));
        go(window, &shell, cx, |window, cx| {
            for _ in 0..steps {
                window.press("down", cx);
            }
            window.press("enter", cx);
        });
    };
    menu_item(1, window, cx);
    go(window, &shell, cx, |window, cx| {
        assert!(window.find("form-title").label().is_some_and(|title| title.contains("Note")), "{:?}", window.find("form-title").label());
        window.press("escape", cx);
    });
    menu_item(2, window, cx);
    go(window, &shell, cx, |window, cx| {
        assert!(window.find("confirmation-title").label().is_some_and(|title| title.contains("offer.pdf") && title.contains("trash")), "{:?}", window.find("confirmation-title").label());
        window.press("escape", cx);
    });
}

#[gpui_kit::test]
fn the_menu_of_a_meeting_opens_each_side_and_its_minutes(cx: &mut TestAppContext) {
    use worktrail_gpui::shell::DryOpen;
    use worktrail_view::workspace::Open;
    let bench = Bench::new("sweep-meeting-menu");
    bench.run(&["init"]);
    let node = bench.node("/", "Case", "project");
    let name = "recording-2026-11-12-09-00";
    let folder = bench.base.join("meetings").join(name);
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join(format!("{name}.mic.m4a")), "").unwrap();
    std::fs::write(folder.join(format!("{name}.microphone.transcript.jsonl")), "{}\n").unwrap();
    std::fs::write(folder.join(format!("{name}.system.transcript.jsonl")), "{}\n").unwrap();
    std::fs::write(folder.join(format!("{name}.minutes.md")), "# Minutes\n").unwrap();
    bench.run(&["meeting", "link", &format!("@{node}"), name]);
    let (window, shell) = open(&bench, cx);
    cx.update(|cx| cx.set_global(DryOpen::default()));
    settle(window, &shell, cx);
    go(window, &shell, cx, |window, cx| window.click(format!("node-{node}"), cx));
    go(window, &shell, cx, |window, cx| window.click("tab-meetings", cx));
    let opened = |cx: &mut TestAppContext| cx.update(|cx| cx.global::<DryOpen>().0.lock().unwrap().pop());
    // The menu's first items: my side, the others' side, the minutes.
    for (steps, ending) in [(1, ".microphone.transcript.jsonl"), (2, ".system.transcript.jsonl"), (3, ".minutes.md")] {
        go(window, &shell, cx, |window, cx| window.right_click("meeting-0", cx));
        go(window, &shell, cx, |window, cx| {
            for _ in 0..steps {
                window.press("down", cx);
            }
            window.press("enter", cx);
        });
        let got = opened(cx);
        assert!(matches!(&got, Some(Open::File(path)) if path.ends_with(ending)), "{steps}: {got:?}");
    }
}

#[gpui_kit::test]
fn the_empty_space_of_attachments_makes_a_folder_and_the_refresh_buttons_read_again(cx: &mut TestAppContext) {
    let bench = Bench::new("sweep-space");
    bench.run(&["init"]);
    let node = bench.node("/", "Case", "project");
    bench.run(&["email", "add", &format!("@{node}"), "m1"]);
    let (window, shell) = open(&bench, cx);
    settle(window, &shell, cx);
    go(window, &shell, cx, |window, cx| window.click(format!("node-{node}"), cx));
    go(window, &shell, cx, |window, cx| window.click("tab-attachments", cx));
    go(window, &shell, cx, |window, cx| window.right_click("attachments-space", cx));
    go(window, &shell, cx, |window, cx| {
        window.press("down", cx);
        window.press("enter", cx);
    });
    go(window, &shell, cx, |window, cx| {
        window.input("Τελικά", cx);
        window.press("enter", cx);
    });
    cx.update(|cx| assert!(shell.read(cx).model().view().mail_folders.iter().any(|folder| folder.name == "Τελικά")));
    // A node made outside the app is listed after the Explorer's Refresh; a recording after the Meetings' Refresh.
    let other = bench.node("/", "Outside", "project");
    go(window, &shell, cx, |window, cx| window.click("refresh", cx));
    go(window, &shell, cx, |window, _| assert!(window.try_find(format!("node-{other}")).is_some()));
    go(window, &shell, cx, |window, cx| window.click("tab-meetings", cx));
    let name = "recording-2026-11-13-09-00";
    std::fs::create_dir_all(bench.base.join("meetings").join(name)).unwrap();
    std::fs::write(bench.base.join("meetings").join(name).join(format!("{name}.transcript.txt")), "x").unwrap();
    bench.run(&["meeting", "link", &format!("@{node}"), name]);
    go(window, &shell, cx, |window, cx| window.click("meetings-refresh", cx));
    cx.update(|cx| assert_eq!(shell.read(cx).model().view().meetings.len(), 1));
}

#[gpui_kit::test]
fn what_is_open_and_the_meetings_order_are_read_back_from_the_preferences(cx: &mut TestAppContext) {
    let bench = Bench::new("sweep-kept");
    bench.run(&["init"]);
    let node = bench.node("/", "Case", "project");
    let other = bench.node("/", "Other", "project");
    let folder = PathBuf::from(bench.run(&["node", "show", &format!("@{node}")])["folder"].as_str().unwrap());
    std::fs::create_dir_all(folder.join("_documents")).unwrap();
    std::fs::write(folder.join("_documents/old.txt"), "o").unwrap();
    bench.run(&["doc", "archive", &format!("@{node}"), "old.txt"]);
    let (window, shell) = open(&bench, cx);
    settle(window, &shell, cx);
    go(window, &shell, cx, |window, cx| window.click(format!("node-{node}"), cx));
    go(window, &shell, cx, |window, cx| window.click("tab-documents", cx));
    go(window, &shell, cx, |window, cx| window.click("documents-history", cx));
    go(window, &shell, cx, |window, cx| window.click("tab-meetings", cx));
    let newest = |cx: &mut TestAppContext| cx.update(|cx| shell.read(cx).kept_for_test().1);
    let before = newest(cx);
    go(window, &shell, cx, |window, cx| window.click("meetings-order", cx));
    // Away to another node and back: both are read again from the preferences, as they were left.
    go(window, &shell, cx, |window, cx| window.click(format!("node-{other}"), cx));
    go(window, &shell, cx, |window, cx| window.click(format!("node-{node}"), cx));
    assert_eq!(newest(cx), !before);
    go(window, &shell, cx, |window, cx| window.click("tab-documents", cx));
    go(window, &shell, cx, |window, _| assert!(window.find("documents-history").label().is_some_and(|label| label.contains("(1)"))));
    cx.update(|cx| assert!(shell.read(cx).kept_for_test().0));
}

#[gpui_kit::test]
fn marks_of_a_hidden_email_a_noted_attachment_one_filed_apart_a_double_click_and_show_hidden(cx: &mut TestAppContext) {
    use worktrail_gpui::shell::DryOpen;
    use worktrail_view::workspace::Open;
    let bench = Bench::new("sweep-marks-2");
    bench.run(&["init"]);
    let node = bench.node("/", "Case", "project");
    bench.run(&["email", "add", &format!("@{node}"), "m1"]);
    let folder = PathBuf::from(bench.run(&["node", "show", &format!("@{node}")])["folder"].as_str().unwrap());
    std::fs::write(folder.join("only.txt"), "x").unwrap();
    bench.run(&["file", "hide", &format!("@{node}"), "only.txt"]);
    let attachments = bench.run(&["attachment", "list", &format!("@{node}")]);
    let file_of = |name: &str| attachments.as_array().unwrap().iter().find(|one| one["name"] == name).unwrap()["file"].as_str().unwrap().to_string();
    let (offer, plan) = (file_of("offer.pdf"), file_of("plan.xlsx"));
    let (window, shell) = open(&bench, cx);
    cx.update(|cx| cx.set_global(DryOpen::default()));
    settle(window, &shell, cx);
    go(window, &shell, cx, |window, cx| window.click(format!("node-{node}"), cx));
    // Files: everything hidden; its "Show Hidden" lists them.
    go(window, &shell, cx, |window, cx| window.click("tab-files", cx));
    go(window, &shell, cx, |window, cx| window.click("files-show-hidden", cx));
    go(window, &shell, cx, |window, _| assert!(window.try_find("files-all-hidden").is_none() && window.try_find("file-0").is_some()));
    // Attachments: a note and a folder of its own show as marks.
    go(window, &shell, cx, |window, cx| window.click("tab-attachments", cx));
    go(window, &shell, cx, |window, cx| window.dispatch_action(row("attachment", &offer, "note"), cx));
    go(window, &shell, cx, |window, cx| {
        window.input("δες", cx);
        window.press("cmd-enter", cx);
    });
    go(window, &shell, cx, |window, cx| window.dispatch_action(row("attachment", &plan, "move-new"), cx));
    go(window, &shell, cx, |window, cx| {
        window.input("Χωριστά", cx);
        window.press("enter", cx);
    });
    let at = |file: &str, cx: &mut TestAppContext| cx.update(|cx| shell.read(cx).model().view().attachments.iter().position(|one| one.file == file).unwrap());
    let marks = |window: &mut gpui_kit::Window, row: &str| (0..4).filter_map(|n| window.try_find(format!("{row}-badge-{n}")).and_then(|badge| badge.label().map(str::to_string))).collect::<Vec<_>>();
    let (io, ip) = (at(&offer, cx), at(&plan, cx));
    go(window, &shell, cx, |window, cx| {
        assert!(marks(window, &format!("attachment-{io}")).contains(&"a note".to_string()));
        window.click("mailfolder-0", cx);
    });
    go(window, &shell, cx, |window, _| assert_eq!(marks(window, &format!("attachment-{ip}")), ["filed apart from its email"]));
    // A double click opens an attachment in its program.
    go(window, &shell, cx, |window, cx| {
        window.click(format!("attachment-{io}"), cx);
        window.double_click(format!("attachment-{io}"), cx);
    });
    assert_eq!(cx.update(|cx| cx.global::<DryOpen>().0.lock().unwrap().pop()), Some(Open::File(offer.clone())));
    // Emails: a hidden email, shown with the hidden ones, has the hidden mark.
    go(window, &shell, cx, |window, cx| window.click("tab-emails", cx));
    let key = cx.update(|cx| shell.read(cx).model().view().emails[0].id());
    go(window, &shell, cx, |window, cx| window.dispatch_action(row("email", &key, "hide"), cx));
    // (Show Hidden is on since the Files' button.)
    go(window, &shell, cx, |window, _| assert!(marks(window, "email-0").contains(&"hidden".to_string()), "{:?}", marks(window, "email-0")));
}
