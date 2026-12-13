//! The Files and Documents tabs: several rows chosen, the bar, folders, the keys, dragging, pasting, versions.

use super::*;
use gpui_kit::{ClipboardItem, Modifiers};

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

fn file_row(shell: &Entity<Shell>, cx: &mut TestAppContext, path: &str) -> (gpui_kit::SharedString, String) {
    cx.update(|cx| {
        let view = shell.read(cx).model().view();
        let at = view.files.iter().position(|file| file.path == path).unwrap_or_else(|| panic!("no file {path}"));
        (format!("file-{at}").into(), view.files[at].file.clone())
    })
}

fn document_row(shell: &Entity<Shell>, cx: &mut TestAppContext, name: &str) -> (gpui_kit::SharedString, String) {
    cx.update(|cx| {
        let view = shell.read(cx).model().view();
        let at = view.documents.iter().position(|document| document.name == name).unwrap_or_else(|| panic!("no document {name}"));
        (format!("document-{at}").into(), view.documents[at].file.clone())
    })
}

fn command() -> Modifiers {
    Modifiers { platform: true, ..Default::default() }
}

#[gpui_kit::test]
fn files_are_chosen_marked_filtered_folded_moved_copied_and_pasted(cx: &mut TestAppContext) {
    let bench = Bench::new("files-tab");
    bench.run(&["init"]);
    let node = bench.node("/", "Case", "project");
    let folder = PathBuf::from(bench.run(&["node", "show", &format!("@{node}")])["folder"].as_str().unwrap());
    std::fs::create_dir_all(folder.join("Sub/Deep")).unwrap();
    for name in ["a.txt", "b.txt", "Sub/c.txt", "Sub/Deep/d.txt"] {
        std::fs::write(folder.join(name), name).unwrap();
    }
    let (window, shell) = open(&bench, cx);
    settle(window, &shell, cx);
    go(window, &shell, cx, |window, cx| window.click(format!("node-{node}"), cx));
    go(window, &shell, cx, |window, cx| window.click("tab-files", cx));
    let (a, a_file) = file_row(&shell, cx, "a.txt");
    let (b, _) = file_row(&shell, cx, "b.txt");
    let (c, c_file) = file_row(&shell, cx, "Sub/c.txt");
    let (sub, sub_file) = file_row(&shell, cx, "Sub");
    let (deep, _) = file_row(&shell, cx, "Sub/Deep");
    // One chosen is shown beside the list; a second with ⌘ makes two, and nothing of one is shown.
    go(window, &shell, cx, |window, cx| {
        assert_eq!(window.find("pane-said").label(), Some("Select a file"));
        window.click(a.clone(), cx);
    });
    go(window, &shell, cx, |window, cx| {
        assert_eq!(window.find("files-selected").label(), Some("1 selected"));
        assert_eq!(window.find("shown-title").label(), Some("a.txt"));
        assert!(window.try_find("preview-open").is_some() && window.try_find("preview-finder").is_some());
        window.click_with_modifiers(b.clone(), command(), cx);
    });
    go(window, &shell, cx, |window, cx| {
        assert_eq!(window.find("files-selected").label(), Some("2 selected"));
        assert_eq!(window.find("pane-said").label(), Some("2 selected"));
        // The bar's Mark As is for all the chosen.
        window.dispatch_action(ask_row("bar", "", "mark-document"), cx);
    });
    let roles = |cx: &mut TestAppContext| cx.update(|cx| shell.read(cx).model().view().files.iter().filter(|file| file.marked.is_some()).map(|file| file.path.clone()).collect::<Vec<_>>());
    assert_eq!(roles(cx), ["a.txt", "b.txt"]);
    // Only the documents; then only what is not marked; then the list of files without folders.
    go(window, &shell, cx, |window, cx| window.dispatch_action(ask_row("bar", "", "filter-document"), cx));
    go(window, &shell, cx, |window, cx| {
        assert!(window.try_find(a.clone()).is_some() && window.try_find(c.clone()).is_none() && window.try_find(sub.clone()).is_none());
        window.dispatch_action(ask_row("bar", "", "filter-none"), cx);
    });
    go(window, &shell, cx, |window, cx| {
        assert!(window.try_find(a.clone()).is_none() && window.try_find(c.clone()).is_some() && window.try_find(sub.clone()).is_some());
        window.dispatch_action(ask_row("bar", "", "filter-all"), cx);
    });
    go(window, &shell, cx, |window, cx| window.click("files-flat", cx));
    go(window, &shell, cx, |window, cx| {
        assert!(window.try_find(sub.clone()).is_none() && window.try_find(c.clone()).is_some());
        window.click("files-tree", cx);
    });
    // Collapse All, Expand All; the chevron; the arrows.
    go(window, &shell, cx, |window, cx| window.click("files-collapse", cx));
    go(window, &shell, cx, |window, cx| {
        assert!(window.try_find(c.clone()).is_none() && window.try_find(sub.clone()).is_some());
        window.click("files-expand", cx);
    });
    go(window, &shell, cx, |window, cx| {
        assert!(window.try_find(c.clone()).is_some());
        window.click(gpui_kit::SharedString::from(format!("{sub}-toggle")), cx);
    });
    go(window, &shell, cx, |window, cx| {
        assert!(window.try_find(c.clone()).is_none());
        window.click(sub.clone(), cx);
    });
    go(window, &shell, cx, |window, cx| window.press("right", cx));
    go(window, &shell, cx, |window, cx| {
        assert!(window.try_find(c.clone()).is_some());
        window.click(c.clone(), cx);
    });
    go(window, &shell, cx, |window, cx| window.press("left", cx));
    go(window, &shell, cx, |window, cx| {
        assert_eq!(window.find("files-selected").label(), Some("1 selected"));
        window.press("left", cx);
    });
    go(window, &shell, cx, |window, cx| {
        assert!(window.try_find(c.clone()).is_none(), "← on a file goes to its folder, ← on the folder closes it");
        window.press("right", cx);
    });
    // ⌘C copies the path of what is chosen; Paste puts what the clipboard holds into the chosen folder.
    go(window, &shell, cx, |window, cx| window.press("cmd-c", cx));
    assert_eq!(cx.read_from_clipboard().and_then(|item| item.text()), Some(sub_file.clone()));
    cx.write_to_clipboard(ClipboardItem::new_string("γεια σου".to_string()));
    go(window, &shell, cx, |window, cx| window.click("files-paste", cx));
    let pasted: Vec<String> = std::fs::read_dir(folder.join("Sub")).unwrap().flatten().map(|entry| entry.file_name().to_string_lossy().into_owned()).filter(|name| name.starts_with("Pasted text")).collect();
    assert_eq!(pasted.len(), 1, "{pasted:?}");
    assert_eq!(std::fs::read_to_string(folder.join("Sub").join(&pasted[0])).unwrap(), "γεια σου");
    // ⇧ takes all from the last click; the menu of a chosen row is for all of them: both go into the folder.
    let ((a, _), (b, _)) = (file_row(&shell, cx, "a.txt"), file_row(&shell, cx, "b.txt"));
    go(window, &shell, cx, |window, cx| window.click(a.clone(), cx));
    go(window, &shell, cx, |window, cx| window.click_with_modifiers(b.clone(), Modifiers { shift: true, ..Default::default() }, cx));
    go(window, &shell, cx, |window, cx| {
        assert_eq!(window.find("files-selected").label(), Some("2 selected"));
        window.dispatch_action(ask_row("file", &a_file, "move:Sub/Deep"), cx);
    });
    let there = |at: &str| std::fs::read_dir(folder.join(at)).unwrap().flatten().map(|entry| entry.file_name().to_string_lossy().into_owned()).collect::<Vec<_>>();
    assert!(folder.join("Sub/Deep/a.txt").exists() && folder.join("Sub/Deep/b.txt").exists() && !folder.join("a.txt").exists(), "{:?} {:?} {:?}", there(""), there("Sub"), there("Sub/Deep"));
    // A row dragged onto a folder goes into it.
    let (c, _) = file_row(&shell, cx, "Sub/c.txt");
    let (deep_now, _) = file_row(&shell, cx, "Sub/Deep");
    let _ = deep;
    go(window, &shell, cx, |window, cx| window.drag_to(c.clone(), deep_now.clone(), cx));
    assert!(folder.join("Sub/Deep/c.txt").exists() && !folder.join("Sub/c.txt").exists());
    let _ = c_file;
    // Hidden: gone from the list until Show Hidden; ⌫ asks before the trash, Return renames.
    let (d, d_file) = file_row(&shell, cx, "Sub/Deep/d.txt");
    go(window, &shell, cx, |window, cx| window.dispatch_action(ask_row("file", &d_file, "hide"), cx));
    go(window, &shell, cx, |window, cx| {
        assert!(window.try_find(d.clone()).is_none());
        window.dispatch_action(ask_row("bar", "", "show-hidden"), cx);
    });
    let (d, _) = file_row(&shell, cx, "Sub/Deep/d.txt");
    go(window, &shell, cx, |window, cx| window.click(d.clone(), cx));
    go(window, &shell, cx, |window, cx| window.press("enter", cx));
    go(window, &shell, cx, |window, cx| {
        assert_eq!(window.find("form-title").label(), Some("Rename “d.txt”"));
        window.press("escape", cx);
    });
    go(window, &shell, cx, |window, cx| window.press("backspace", cx));
    go(window, &shell, cx, |window, cx| {
        assert!(window.try_find("confirmation-title").is_some());
        window.press("enter", cx);
    });
    assert!(!folder.join("Sub/Deep/d.txt").exists());
    // A file that is a document is found among the files from the Documents tab.
    let (_, moved) = file_row(&shell, cx, "Sub/Deep/a.txt");
    go(window, &shell, cx, |window, cx| window.click("files-collapse", cx));
    go(window, &shell, cx, |window, cx| window.click("tab-documents", cx));
    go(window, &shell, cx, |window, cx| window.dispatch_action(ask_row("document", &moved, "source"), cx));
    let (a, _) = file_row(&shell, cx, "Sub/Deep/a.txt");
    go(window, &shell, cx, |window, _| {
        assert_eq!(window.find("files-selected").label(), Some("1 selected"));
        assert_eq!(window.find("shown-title").label(), Some("a.txt"));
        assert!(window.try_find(a.clone()).is_some(), "the folders above it are open again");
    });
}

#[gpui_kit::test]
fn documents_are_sorted_put_in_folders_linked_as_versions_and_compared(cx: &mut TestAppContext) {
    let bench = Bench::new("documents-tab");
    bench.run(&["init"]);
    let node = bench.node("/", "Case", "project");
    let folder = PathBuf::from(bench.run(&["node", "show", &format!("@{node}")])["folder"].as_str().unwrap());
    std::fs::create_dir_all(folder.join("_documents")).unwrap();
    std::fs::write(folder.join("_documents/Πρόταση v1.txt"), "Η τιμή είναι εκατό ευρώ.\n\nΗ παράδοση γίνεται τον Μάιο.").unwrap();
    std::fs::write(folder.join("_documents/Πρόταση v2.txt"), "Η τιμή είναι διακόσια ευρώ.\n\nΗ παράδοση γίνεται τον Μάιο.").unwrap();
    std::fs::write(folder.join("_documents/Άλλο.txt"), "Κάτι άλλο.").unwrap();
    bench.run(&["doc", "folder", "add", &format!("@{node}"), "Συμβάσεις"]);
    let (window, shell) = open(&bench, cx);
    settle(window, &shell, cx);
    go(window, &shell, cx, |window, cx| window.click(format!("node-{node}"), cx));
    go(window, &shell, cx, |window, cx| window.click("tab-documents", cx));
    let (v1, v1_file) = document_row(&shell, cx, "Πρόταση v1.txt");
    let (v2, v2_file) = document_row(&shell, cx, "Πρόταση v2.txt");
    let (other, other_file) = document_row(&shell, cx, "Άλλο.txt");
    // The order: by name, the same item again turns it round; it is kept for the next window.
    go(window, &shell, cx, |window, cx| {
        assert_eq!(window.find("pane-said").label(), Some("Select a document"));
        assert_eq!(window.find("documents-sort").label(), Some("Sort: Name"));
        window.dispatch_action(ask_row("bar", "", "sort-name"), cx);
    });
    go(window, &shell, cx, |window, cx| {
        assert_eq!(window.find("documents-sort").label(), Some("Sort: Name, Z to A"));
        assert!(window.find(v2.clone()).bounds().origin.y < window.find(v1.clone()).bounds().origin.y);
        window.dispatch_action(ask_row("bar", "", "sort-date"), cx);
    });
    go(window, &shell, cx, |window, cx| {
        assert_eq!(window.find("documents-sort").label(), Some("Sort: Newest First"));
        window.dispatch_action(ask_row("bar", "", "sort-name"), cx);
    });
    // Two chosen: named beside the list, and linked as versions from the menu of one of them.
    go(window, &shell, cx, |window, cx| window.click(v1.clone(), cx));
    go(window, &shell, cx, |window, cx| {
        assert_eq!(window.find("shown-title").label(), Some("Πρόταση v1.txt"));
        assert!(window.try_find("doc-open").is_some() && window.try_find("doc-rename").is_some() && window.try_find("versions").is_none());
        window.click_with_modifiers(v2.clone(), command(), cx);
    });
    go(window, &shell, cx, |window, cx| {
        assert_eq!(window.find("pane-said").label(), Some("2 documents selected"));
        assert_eq!(window.find("pane-trash").label(), Some("Move 2 Documents to Trash…"));
        window.dispatch_action(ask_row("document", &v1_file, "link"), cx);
    });
    let versions = |cx: &mut TestAppContext| cx.update(|cx| shell.read(cx).model().view().documents.iter().filter_map(|document| document.version.as_ref().map(|version| format!("{} v{}/{}", document.name, version.number, version.of))).collect::<Vec<_>>());
    assert_eq!(versions(cx), ["Πρόταση v1.txt v1/2", "Πρόταση v2.txt v2/2"]);
    // The later version shows its line, and what changed since the one before.
    go(window, &shell, cx, |window, cx| window.click(v2.clone(), cx));
    go(window, &shell, cx, |window, cx| {
        assert!(window.try_find("version-1").is_some() && window.try_find("version-2").is_some());
        assert!(window.try_find("changes").is_none());
        window.click("changes-toggle", cx);
    });
    // The comparison is asked 0.3 s after the document is shown.
    cx.executor().advance_clock(std::time::Duration::from_millis(400));
    go(window, &shell, cx, |_, _| {});
    go(window, &shell, cx, |window, _| {
        let head = window.find("changes-head").label().unwrap_or_default().to_string();
        assert!(head.starts_with("Since v1 · Πρόταση v1.txt · 1 changed"), "{head}");
        assert_eq!(window.find("changes-at").label(), Some("1 of 1"));
        let detail = window.find("changes-detail").label().unwrap_or_default().to_string();
        assert!(detail.contains("[-εκατό-]") && detail.contains("{+διακόσια+}"), "{detail}");
        assert!(window.find("mark-1").label().is_some_and(|label| label.ends_with("1 · changed")));
    });
    // The panel's lower edge is dragged: dragged up to its own head, it is as low as it goes, and that is kept.
    go(window, &shell, cx, |window, cx| window.drag_to("changes-edge", "changes-head", cx));
    let kept = cx.update(|cx| worktrail_view::memory::Store::text(&*cx.global::<worktrail_gpui::keys::Keys>().store(), "view.documents.changes.height"));
    assert_eq!(kept.as_deref(), Some("80"), "{kept:?}");
    // The earlier version from the strip: it has none before it, so no Changes.
    go(window, &shell, cx, |window, cx| window.click("version-1", cx));
    go(window, &shell, cx, |window, cx| {
        assert_eq!(window.find("shown-title").label(), Some("Πρόταση v1.txt"));
        assert!(window.try_find("changes-toggle").is_none() && window.try_find("changes").is_none());
        window.click("version-2", cx);
    });
    go(window, &shell, cx, |_, _| {});
    go(window, &shell, cx, |window, cx| {
        assert!(window.try_find("changes-head").is_some(), "the panel is remembered");
        window.click("changes-close", cx);
    });
    go(window, &shell, cx, |window, cx| {
        assert!(window.try_find("changes").is_none());
        // Taken out of its line.
        window.dispatch_action(ask_row("document", &v2_file, "unlink"), cx);
    });
    assert_eq!(versions(cx), Vec::<String>::new());
    // "This Is the Version After" links two the other way round.
    go(window, &shell, cx, |window, cx| window.dispatch_action(Box::new(RowDo { row: "document".into(), key: v1_file.clone().into(), what: format!("after:{v2_file}").into() }), cx));
    assert_eq!(versions(cx), ["Πρόταση v1.txt v2/2", "Πρόταση v2.txt v1/2"]);
    // Into a folder from the menu, and by dragging; the folder closes and opens, and that is kept.
    go(window, &shell, cx, |window, cx| window.dispatch_action(ask_row("document", &other_file, "folder:Συμβάσεις"), cx));
    go(window, &shell, cx, |window, cx| {
        assert_eq!(window.find("folder-0").label(), Some("Συμβάσεις · 1 · open"));
        window.drag_to(v1.clone(), "folder-0", cx);
    });
    go(window, &shell, cx, |window, cx| {
        assert_eq!(window.find("folder-0").label(), Some("Συμβάσεις · 2 · open"));
        window.click("folder-0", cx);
    });
    go(window, &shell, cx, |window, cx| {
        assert_eq!(window.find("folder-0").label(), Some("Συμβάσεις · 2 · closed"));
        assert!(window.try_find(other.clone()).is_none() && window.try_find(v2.clone()).is_some());
        window.click("folder-0", cx);
    });
    // In its folder the document is another file on the disk.
    let (_, other_file) = document_row(&shell, cx, "Άλλο.txt");
    go(window, &shell, cx, |window, cx| window.dispatch_action(ask_row("document", &other_file, "folder:"), cx));
    cx.update(|cx| assert_eq!(shell.read(cx).model().view().documents.iter().filter(|document| document.in_folder() == "Συμβάσεις").count(), 1));
    // What the clipboard holds becomes a document; ⌫ on a chosen document asks before the trash.
    cx.write_to_clipboard(ClipboardItem::new_string("σημείωση".to_string()));
    go(window, &shell, cx, |window, cx| window.dispatch_action(ask_row("bar", "", "documents-paste"), cx));
    cx.update(|cx| assert!(shell.read(cx).model().view().documents.iter().any(|document| document.name.starts_with("Pasted text"))));
    let (other, _) = document_row(&shell, cx, "Άλλο.txt");
    go(window, &shell, cx, |window, cx| window.click(other.clone(), cx));
    go(window, &shell, cx, |window, cx| window.press("backspace", cx));
    go(window, &shell, cx, |window, cx| {
        assert!(window.try_find("confirmation-title").is_some());
        window.press("enter", cx);
    });
    assert!(!folder.join("_documents/Άλλο.txt").exists());
}

#[gpui_kit::test]
fn the_keys_of_a_list_are_a_text_fields_while_it_is_typed_in(cx: &mut TestAppContext) {
    let bench = Bench::new("list-keys-fields");
    bench.run(&["init"]);
    let node = bench.node("/", "Case", "project");
    let folder = PathBuf::from(bench.run(&["node", "show", &format!("@{node}")])["folder"].as_str().unwrap());
    for name in ["a.txt", "b.txt"] {
        std::fs::write(folder.join(name), name).unwrap();
    }
    let (window, shell) = open(&bench, cx);
    settle(window, &shell, cx);
    go(window, &shell, cx, |window, cx| window.click(format!("node-{node}"), cx));
    go(window, &shell, cx, |window, cx| window.click("tab-files", cx));
    go(window, &shell, cx, |window, cx| window.click("file-0", cx));
    let chosen = cx.update(|cx| shell.read(cx).chosen());
    assert_eq!(chosen.len(), 1);
    // With a file chosen, ⌫ in the list asks about the trash…
    go(window, &shell, cx, |window, cx| window.press("backspace", cx));
    go(window, &shell, cx, |window, cx| {
        assert!(window.try_find("confirmation-title").is_some());
        window.press("escape", cx);
    });
    // …and in a field of the window it only deletes a letter; arrows and Return stay the field's too.
    for field in ["search", "status"] {
        go(window, &shell, cx, |window, cx| {
            window.click(field, cx);
            window.input("ab", cx);
            window.press("backspace", cx);
            window.press("delete", cx);
            window.press("left", cx);
            window.press("down", cx);
            window.press("up", cx);
        });
        go(window, &shell, cx, |window, _| {
            assert_eq!(window.find(field).value(), Some("a"), "{field}");
            assert!(window.try_find("confirmation-title").is_none(), "{field}: ⌫ asked about the trash");
            assert!(window.try_find("form-title").is_none(), "{field}: a key opened a sheet");
        });
        cx.update(|cx| assert_eq!(shell.read(cx).chosen(), chosen, "{field}"));
    }
    assert!(folder.join("a.txt").exists() && folder.join("b.txt").exists());
}
