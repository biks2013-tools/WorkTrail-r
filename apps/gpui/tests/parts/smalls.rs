//! Small things of the main window: the reference sheet, the meeting sheet's Escape, the search in transcripts,
//! the message of a failure, and the files marked as emails under Emails.

use super::*;
use worktrail_gpui::keys::Operate;

fn go(window: WindowHandle<Root>, shell: &Entity<Shell>, cx: &mut TestAppContext, act: impl FnOnce(&mut gpui_kit::Window, &mut gpui_kit::App)) {
    cx.update_window(window.into(), |_, window, cx| act(window, cx)).unwrap();
    for _ in 0..3 {
        cx.run_until_parked();
        settle(window, shell, cx);
    }
}

#[gpui_kit::test]
fn a_reference_is_added_from_its_sheet_and_the_sheets_go_with_escape(cx: &mut TestAppContext) {
    let bench = Bench::new("smalls-reference");
    bench.run(&["init"]);
    let a = bench.node("/", "A", "project");
    let b = bench.node("/", "B", "project");
    let (window, shell) = open(&bench, cx);
    settle(window, &shell, cx);
    go(window, &shell, cx, |window, cx| window.click(format!("node-{a}"), cx));
    // The meeting sheet: Escape closes it.
    go(window, &shell, cx, |window, cx| window.dispatch_action(Box::new(Operate::of(ShortcutAction::LinkMeeting)), cx));
    go(window, &shell, cx, |window, cx| {
        assert_eq!(window.find("form-title").label(), Some("Link meetings to this node"));
        window.press("escape", cx);
    });
    go(window, &shell, cx, |window, cx| {
        assert!(window.try_find("form-title").is_none());
        window.dispatch_action(Box::new(Operate::of(ShortcutAction::AddReference)), cx);
    });
    // Every node but this one; Escape leaves nothing behind.
    go(window, &shell, cx, |window, cx| {
        assert_eq!(window.find("form-title").label(), Some("Add a reference to…"));
        assert!(window.try_find(format!("form-node-{a}")).is_none());
        assert!(window.try_find(format!("form-node-{b}")).is_some());
        window.press("escape", cx);
    });
    assert!(bench.run(&["ref", "list", &format!("@{a}")])["outgoing"].as_array().unwrap().is_empty());
    go(window, &shell, cx, |window, cx| window.dispatch_action(Box::new(Operate::of(ShortcutAction::AddReference)), cx));
    go(window, &shell, cx, |window, cx| {
        window.click(format!("form-node-{b}"), cx);
        window.click("form-extra", cx);
        window.input("the same client", cx);
        window.press("enter", cx);
    });
    go(window, &shell, cx, |window, _| assert!(window.try_find("form-title").is_none()));
    let outgoing = bench.run(&["ref", "list", &format!("@{a}")])["outgoing"].clone();
    assert_eq!(outgoing.as_array().unwrap().len(), 1, "{outgoing}");
    assert_eq!(outgoing[0]["note"], "the same client");
}

#[gpui_kit::test]
fn the_search_asks_again_in_transcripts_and_a_failure_is_put_away_with_return(cx: &mut TestAppContext) {
    let bench = Bench::new("smalls-search");
    bench.run(&["init"]);
    let node = bench.node("/", "Case", "project");
    let folder = PathBuf::from(bench.run(&["node", "show", &format!("@{node}")])["folder"].as_str().unwrap());
    std::fs::write(folder.join("a.txt"), "μοναδικότητα").unwrap();
    bench.run(&["file", "mark", &format!("@{node}"), "a.txt", "--as", "email"]);
    let (window, shell) = open(&bench, cx);
    settle(window, &shell, cx);
    go(window, &shell, cx, |window, cx| window.click(format!("node-{node}"), cx));
    // The files marked as emails, under Emails: opened among the files.
    go(window, &shell, cx, |window, cx| window.click("tab-emails", cx));
    go(window, &shell, cx, |window, cx| {
        assert_eq!(window.find("marked-title").label(), Some("Files of the case marked as emails (1)"));
        assert_eq!(window.find("marked-0").label(), Some("a.txt"));
        window.click("marked-0-files", cx);
    });
    cx.update(|cx| {
        assert_eq!(shell.read(cx).model().view().tab, DetailTab::Files);
        assert_eq!(shell.read(cx).chosen().len(), 1);
    });
    go(window, &shell, cx, |window, cx| {
        window.click("search", cx);
        window.input("μοναδικότητα", cx);
        window.press("enter", cx);
    });
    go(window, &shell, cx, |window, cx| {
        assert_eq!(window.find("search-transcripts").label(), Some("☐ Also in meeting transcripts"));
        assert!(window.find("hits-said").label().is_some_and(|said| said.ends_with("result(s) for “μοναδικότητα”")), "{:?}", window.find("hits-said").label());
        assert!(window.find("hit-0").label().is_some_and(|said| said.contains("μοναδικότητα")));
        window.click("search-transcripts", cx);
    });
    go(window, &shell, cx, |window, _| assert_eq!(window.find("search-transcripts").label(), Some("☑ Also in meeting transcripts")));
    // Nothing found says so; a result opens its node.
    go(window, &shell, cx, |window, cx| window.click("hit-0", cx));
    cx.update(|cx| assert_eq!(shell.read(cx).model().view().selection.as_deref(), Some(node.as_str())));
    go(window, &shell, cx, |window, cx| {
        window.click("search", cx);
        window.press("cmd-a", cx);
        window.input("ζζζ", cx);
        window.press("enter", cx);
    });
    go(window, &shell, cx, |window, _| assert_eq!(window.find("hits-said").label(), Some("Nothing found for “ζζζ”")));
    cx.update(|cx| assert!(shell.read(cx).model().view().search_transcripts));
    // A failure is said in its line; Return with the keys in the window puts it away.
    cx.update(|cx| shell.read(cx).model().say("Something failed."));
    cx.update_window(window.into(), |_, window, cx| {
        shell.update(cx, |shell, cx| shell.settle(cx));
        window.render_frame(cx);
        assert_eq!(window.find("error").label(), Some("Something failed."));
        window.click("tab-notes", cx);
        window.press("enter", cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.update(|cx| assert_eq!(shell.read(cx).model().view().error_message, None));
}

#[gpui_kit::test]
fn an_emails_text_shows_its_meeting_its_links_and_what_it_quotes_folded(cx: &mut TestAppContext) {
    let bench = Bench::new("smalls-email-text");
    bench.run(&["init"]);
    let node = bench.node("/", "Mail", "project");
    bench.run(&["email", "add", &format!("@{node}"), "m1"]);
    let folder = PathBuf::from(bench.run(&["node", "show", &format!("@{node}")])["folder"].as_str().unwrap());
    let body = std::fs::read_dir(folder.join("_emails")).unwrap().map(|entry| entry.unwrap().path().join("body.md")).find(|path| path.exists()).unwrap();
    std::fs::write(&body, "# Subject\n\n- From: A\n\n---\n\n-----Original Appointment-----\nSubject: Mtg\nWhen: Monday, September 28, 2026 3:00 PM-4:00 PM (UTC+02:00) Athens.\nWhere: Odos 1; Microsoft Teams Meeting\n\nSee the plan<https://example.com/plan> please.\n\n> On Monday Anna wrote:\n> the older text\n").unwrap();
    let (window, shell) = open(&bench, cx);
    settle(window, &shell, cx);
    go(window, &shell, cx, |window, cx| window.click(format!("node-{node}"), cx));
    go(window, &shell, cx, |window, cx| window.click("tab-emails", cx));
    go(window, &shell, cx, |window, cx| window.click("email-0", cx));
    go(window, &shell, cx, |window, cx| {
        let card = window.find("meeting-card").label().unwrap_or_default().to_string();
        assert!(card.starts_with("Meeting · ") || card.starts_with("Meeting"), "{card}");
        assert!(card.contains("When: Monday, September 28, 2026") && card.contains("Where: Odos 1"), "{card}");
        let own = window.find("email-own").label().unwrap_or_default().to_string();
        assert!(own.contains("See the plan please.") || own.contains("See the plan"), "{own}");
        assert_eq!(window.find("email-own-link-1").label(), Some("https://example.com/plan"));
        // What it quotes is folded until asked for.
        assert!(window.try_find("email-quote-0").is_none());
        assert_eq!(window.find("email-quoted").label(), Some("Show the earlier messages it quotes"));
        window.click("email-quoted", cx);
    });
    go(window, &shell, cx, |window, _| {
        assert!(window.find("email-quote-0").label().is_some_and(|label| label.starts_with("[1] ")), "{:?}", window.find("email-quote-0").label());
        assert_eq!(window.find("email-quoted").label(), Some("Hide the earlier messages it quotes"));
    });
}

#[gpui_kit::test]
fn an_html_file_is_a_page_or_its_source_and_an_office_file_is_pages_or_opened(cx: &mut TestAppContext) {
    let bench = Bench::new("smalls-viewer");
    bench.run(&["init"]);
    let node = bench.node("/", "Case", "project");
    let folder = PathBuf::from(bench.run(&["node", "show", &format!("@{node}")])["folder"].as_str().unwrap());
    std::fs::write(folder.join("a.docx"), "not really Word").unwrap();
    std::fs::write(folder.join("b.html"), "<h1>Hello</h1><script>document.title='x'</script>").unwrap();
    let (window, shell) = open(&bench, cx);
    settle(window, &shell, cx);
    go(window, &shell, cx, |window, cx| window.click(format!("node-{node}"), cx));
    go(window, &shell, cx, |window, cx| window.click("tab-files", cx));
    let row = |name: &str, cx: &mut TestAppContext| {
        let listed = cx.update(|cx| shell.read(cx).listed());
        format!("file-{}", listed.iter().position(|key| key.ends_with(name)).unwrap())
    };
    let store = cx.update(|cx| cx.global::<worktrail_gpui::keys::Keys>().store());
    // HTML: a page by default; its source on asking; its scripts kept off for every file once turned off.
    let html = row("b.html", cx);
    go(window, &shell, cx, |window, cx| window.click(html, cx));
    go(window, &shell, cx, |window, cx| {
        assert_eq!(window.find("viewer-page").label(), Some("Page"));
        assert_eq!(window.find("viewer-scripts").label(), Some("☑ Run its scripts"));
        assert!(window.try_find("html-page").is_some() || window.try_find("html-problem").is_some());
        window.click("viewer-scripts", cx);
    });
    assert_eq!(worktrail_view::memory::Store::flag(&*store, shell::SCRIPTS_KEY), Some(false));
    go(window, &shell, cx, |window, cx| {
        assert_eq!(window.find("viewer-scripts").label(), Some("☐ Run its scripts"));
        window.click("viewer-source", cx);
    });
    go(window, &shell, cx, |window, _| assert!(window.find("html-source").label().is_some_and(|text| text.contains("<h1>Hello</h1>"))));
    // A page that goes elsewhere by itself or by a click opens nothing without a yes; the address is shown whole.
    cx.update(|cx| shell.update(cx, |shell, cx| shell.page_went(vec!["file:///etc/hosts".into(), "https://example.com/x?y=1".into()], cx)));
    // The system's own alert, which answers Return and Escape whatever holds the keyboard.
    let (asked, detail) = cx.pending_prompt().expect("asked");
    assert_eq!(asked, "Open this address?");
    assert!(detail.contains("https://example.com/x?y=1"), "{detail}");
    // While it is open, another address is not asked about.
    cx.update(|cx| shell.update(cx, |shell, cx| shell.page_went(vec!["https://example.com/other".into()], cx)));
    cx.simulate_prompt_answer("Cancel");
    go(window, &shell, cx, |_, _| {});
    assert!(!cx.has_pending_prompt());
    // Only web and mail addresses are asked about at all; and once refused, the page asks nothing more while it is
    // shown (a page that goes elsewhere on a timer).
    cx.update(|cx| shell.update(cx, |shell, cx| shell.page_went(vec!["file:///etc/hosts".into()], cx)));
    assert!(!cx.has_pending_prompt());
    go(window, &shell, cx, |window, cx| window.click("viewer-page", cx));
    cx.update(|cx| shell.update(cx, |shell, cx| shell.page_went(vec!["https://example.com/again".into()], cx)));
    assert!(!cx.has_pending_prompt(), "a page refused asks nothing more");
    // A Word file: its pages are made through LibreOffice; when they cannot be, why, and "Open".
    let word = row("a.docx", cx);
    go(window, &shell, cx, |window, cx| window.click(word, cx));
    go(window, &shell, cx, |window, cx| {
        assert_eq!(window.find("viewer-pages").label(), Some("Pages"));
        assert!(window.find("viewer-unpaged").label().is_some_and(|said| !said.is_empty()));
        window.click("viewer-quicklook", cx);
    });
    assert_eq!(worktrail_view::memory::Store::flag(&*store, shell::QUICK_LOOK_KEY), Some(true));
    go(window, &shell, cx, |window, _| {
        assert!(window.try_find("viewer-unpaged").is_none());
        assert_eq!(window.find("open-other").label(), Some("Open"));
    });
    // What is in view is told to the assistant; leaving the viewer clears it.
    cx.update(|cx| {
        let viewing = shell.read(cx).model().view().viewing.expect("told");
        assert!(viewing.file.ends_with("a.docx") && viewing.tab == "files");
    });
    go(window, &shell, cx, |window, cx| window.click("tab-notes", cx));
    cx.update(|cx| assert_eq!(shell.read(cx).model().view().viewing, None));
}

#[gpui_kit::test]
fn the_list_beside_a_file_keeps_its_width_and_can_be_closed(cx: &mut TestAppContext) {
    let bench = Bench::new("smalls-split");
    bench.run(&["init"]);
    let node = bench.node("/", "Case", "project");
    let folder = PathBuf::from(bench.run(&["node", "show", &format!("@{node}")])["folder"].as_str().unwrap());
    std::fs::write(folder.join("a.txt"), "a").unwrap();
    let (window, shell) = open(&bench, cx);
    settle(window, &shell, cx);
    let store = cx.update(|cx| cx.global::<worktrail_gpui::keys::Keys>().store());
    // The width the list was left at, for Files.
    worktrail_view::memory::Store::put(&*store, "view.split.files", worktrail_view::memory::StoredValue::Number(340.)).unwrap();
    go(window, &shell, cx, |window, cx| window.click(format!("node-{node}"), cx));
    go(window, &shell, cx, |window, cx| window.click("tab-files", cx));
    go(window, &shell, cx, |window, cx| window.click("file-0", cx));
    go(window, &shell, cx, |window, cx| {
        let row = window.find("file-0").bounds();
        assert!((f32::from(row.size.width) - 340.).abs() < 2., "{row:?}");
        assert_eq!(window.find("list-toggle").label(), Some("Hide the list"));
        window.click("list-toggle", cx);
    });
    go(window, &shell, cx, |window, cx| {
        assert!(window.try_find("file-0").is_none());
        assert_eq!(window.find("list-toggle").label(), Some("Show the list"));
        window.click("list-toggle", cx);
    });
    assert_eq!(worktrail_view::memory::Store::flag(&*store, "view.split.files.closed"), Some(false));
    go(window, &shell, cx, |window, _| {
        let row = window.find("file-0").bounds();
        assert!((f32::from(row.size.width) - 340.).abs() < 2., "opened again at the kept width: {row:?}");
    });
}

#[gpui_kit::test]
fn the_list_can_be_closed_and_opened_with_nothing_shown_beside_it(cx: &mut TestAppContext) {
    // Upstream's fold is on the divider whatever is beside the list (BUG-072): with no item chosen too, and with the
    // list closed and nothing shown, so that a closed list can always be brought back.
    let bench = Bench::new("smalls-fold");
    bench.run(&["init"]);
    let node = bench.node("/", "Case", "project");
    bench.run(&["email", "add", &format!("@{node}"), "m1"]);
    let folder = PathBuf::from(bench.run(&["node", "show", &format!("@{node}")])["folder"].as_str().unwrap());
    std::fs::write(folder.join("a.txt"), "a").unwrap();
    std::fs::create_dir_all(folder.join("_documents")).unwrap();
    std::fs::write(folder.join("_documents/d.txt"), "d").unwrap();
    let (window, shell) = open(&bench, cx);
    settle(window, &shell, cx);
    let store = cx.update(|cx| cx.global::<worktrail_gpui::keys::Keys>().store());
    go(window, &shell, cx, |window, cx| window.click(format!("node-{node}"), cx));
    for (tab, row, key) in [("tab-files", "file-0", "view.split.files.closed"), ("tab-documents", "document-0", "view.split.documents.closed"), ("tab-emails", "email-0", "view.split.emails.closed")] {
        go(window, &shell, cx, |window, cx| window.click(tab, cx));
        go(window, &shell, cx, |window, cx| {
            assert!(window.try_find("pane-said").is_some(), "{tab}: nothing is shown beside the list");
            assert_eq!(window.find("list-toggle").label(), Some("Hide the list"), "{tab}");
            window.click("list-toggle", cx);
        });
        assert_eq!(worktrail_view::memory::Store::flag(&*store, key), Some(true), "{tab}");
        go(window, &shell, cx, |window, cx| {
            assert!(window.try_find(row).is_none(), "{tab}: the list is closed");
            assert_eq!(window.find("list-toggle").label(), Some("Show the list"), "{tab}");
            window.click("list-toggle", cx);
        });
        go(window, &shell, cx, |window, _| assert!(window.try_find(row).is_some(), "{tab}: the list is back"));
    }
    // Closed while a file is shown, then the file closed: the button is still there.
    go(window, &shell, cx, |window, cx| window.click("tab-files", cx));
    go(window, &shell, cx, |window, cx| window.click("file-0", cx));
    go(window, &shell, cx, |window, cx| window.click("list-toggle", cx));
    go(window, &shell, cx, |window, cx| window.click("close-shown", cx));
    go(window, &shell, cx, |window, cx| {
        assert!(window.try_find("file-0").is_none());
        assert_eq!(window.find("list-toggle").label(), Some("Show the list"));
        window.click("list-toggle", cx);
    });
    go(window, &shell, cx, |window, _| {
        let row = window.find("file-0").bounds();
        assert!((f32::from(row.size.width) - 520.).abs() < 2., "opened again at the kept width (the ideal): {row:?}");
    });
}

#[gpui_kit::test]
fn the_project_explorer_is_put_away_and_brought_back_by_its_button(cx: &mut TestAppContext) {
    // REQ-234: a button on the Project Explorer's line, as a list's, does what its hot key does; put away, a strip
    // keeps the button that brings it back.
    let bench = Bench::new("smalls-explorer-fold");
    bench.run(&["init"]);
    let node = bench.node("/", "Case", "project");
    let (window, shell) = open(&bench, cx);
    settle(window, &shell, cx);
    let row = || gpui_kit::SharedString::from(format!("node-{node}"));
    // With no node shown it cannot be put away: there would be nothing else in the window.
    go(window, &shell, cx, |window, _| assert!(window.try_find("explorer-toggle").is_none()));
    go(window, &shell, cx, |window, cx| window.click(row(), cx));
    go(window, &shell, cx, |window, cx| {
        assert_eq!(window.find("explorer-toggle").label(), Some("Hide the Project Explorer"));
        window.click("explorer-toggle", cx);
    });
    let store = cx.update(|cx| cx.global::<worktrail_gpui::keys::Keys>().store());
    assert_eq!(worktrail_view::memory::Store::flag(&*store, "view.explorer.hidden"), Some(true));
    go(window, &shell, cx, |window, cx| {
        assert!(window.try_find(row()).is_none(), "put away");
        assert_eq!(window.find("explorer-toggle").label(), Some("Show the Project Explorer"));
        window.click("explorer-toggle", cx);
    });
    assert_ne!(worktrail_view::memory::Store::flag(&*store, "view.explorer.hidden"), Some(true));
    go(window, &shell, cx, |window, _| assert!(window.try_find(row()).is_some(), "brought back"));
}

#[gpui_kit::test]
fn a_link_of_a_markdown_text_opens_only_a_web_or_mail_address(cx: &mut TestAppContext) {
    use worktrail_gpui::markdown::{OpenLink, followed};
    use worktrail_gpui::shell::DryOpen;
    use worktrail_view::workspace::Open;
    assert!(followed("https://example.com/x") && followed("mailto:a@b.c"));
    assert!(!followed("file:///etc/hosts") && !followed("cmux://open") && !followed("javascript:alert(1)") && !followed("/etc/hosts"));
    let bench = Bench::new("smalls-links");
    bench.run(&["init"]);
    let (window, shell) = open(&bench, cx);
    cx.update(|cx| cx.set_global(DryOpen::default()));
    settle(window, &shell, cx);
    for url in ["file:///etc/hosts", "cmux://open", "https://example.com/x"] {
        go(window, &shell, cx, |window, cx| window.dispatch_action(Box::new(OpenLink { url: url.into() }), cx));
    }
    let opened = cx.update(|cx| cx.global::<DryOpen>().0.lock().unwrap().clone());
    assert_eq!(opened, [Open::Link("https://example.com/x".into())]);
}

#[gpui_kit::test]
fn documents_and_emails_keep_their_lists_widths_apart(cx: &mut TestAppContext) {
    let bench = Bench::new("smalls-split-two");
    bench.run(&["init"]);
    let node = bench.node("/", "Case", "project");
    bench.run(&["email", "add", &format!("@{node}"), "m1"]);
    let folder = PathBuf::from(bench.run(&["node", "show", &format!("@{node}")])["folder"].as_str().unwrap());
    std::fs::create_dir_all(folder.join("_documents")).unwrap();
    std::fs::write(folder.join("_documents/d.txt"), "d").unwrap();
    let (window, shell) = open(&bench, cx);
    settle(window, &shell, cx);
    let store = cx.update(|cx| cx.global::<worktrail_gpui::keys::Keys>().store());
    worktrail_view::memory::Store::put(&*store, "view.split.documents", worktrail_view::memory::StoredValue::Number(250.)).unwrap();
    worktrail_view::memory::Store::put(&*store, "view.split.emails", worktrail_view::memory::StoredValue::Number(310.)).unwrap();
    go(window, &shell, cx, |window, cx| window.click(format!("node-{node}"), cx));
    for (tab, row, width) in [("tab-documents", "document-0", 250.), ("tab-emails", "email-0", 310.)] {
        go(window, &shell, cx, |window, cx| window.click(tab, cx));
        go(window, &shell, cx, |window, cx| window.click(row, cx));
        go(window, &shell, cx, |window, _| {
            let bounds = window.find(row).bounds();
            assert!((f32::from(bounds.size.width) - width).abs() < 2., "{tab}: {bounds:?}");
        });
    }
    // Closed for Emails only: Documents keeps its list.
    go(window, &shell, cx, |window, cx| window.click("list-toggle", cx));
    assert_eq!(worktrail_view::memory::Store::flag(&*store, "view.split.emails.closed"), Some(true));
    go(window, &shell, cx, |window, cx| window.click("tab-documents", cx));
    go(window, &shell, cx, |window, _| assert!(window.try_find("document-0").is_some()));
}

#[gpui_kit::test]
fn the_explorer_is_as_wide_as_it_was_left_and_the_window_makes_room_for_the_assistant(cx: &mut TestAppContext) {
    let bench = Bench::new("smalls-explorer-width");
    bench.run(&["init"]);
    let node = bench.node("/", "Case", "project");
    let (window, shell) = open(&bench, cx);
    settle(window, &shell, cx);
    // Dragged far onto the node's side: as wide as it may be, and kept.
    go(window, &shell, cx, |window, cx| window.click(format!("node-{node}"), cx));
    go(window, &shell, cx, |window, cx| window.drag_to("explorer-edge", "tab-references", cx));
    let store = cx.update(|cx| cx.global::<worktrail_gpui::keys::Keys>().store());
    go(window, &shell, cx, |window, _| assert!((f32::from(window.find("explorer").bounds().size.width) - 460.).abs() < 1.));
    assert_eq!(worktrail_view::memory::Store::number(&*store, shell::EXPLORER_WIDTH_KEY), Some(460.));
    // The assistant in its panel: the window is made at least 1300 wide.
    go(window, &shell, cx, |window, cx| window.click("toolbar-assistant", cx));
    go(window, &shell, cx, |_, _| {});
    let wide = cx.update_window(window.into(), |_, window, _| window.bounds().size.width).unwrap();
    assert!(wide >= px(1300.), "{wide:?}");
}

#[gpui_kit::test]
fn the_start_screen_of_a_folder_that_is_not_a_tree_yet(cx: &mut TestAppContext) {
    let bench = Bench::new("smalls-start");
    let (window, shell) = open(&bench, cx);
    settle(window, &shell, cx);
    // The tree's folder has no marker yet: the screen that offers three ways in.
    go(window, &shell, cx, |window, _| assert!(window.try_find("init-folders").is_some() && window.try_find("create-root").is_some() && window.try_find("init-collections").is_some()));
    go(window, &shell, cx, |window, cx| window.click("init-folders", cx));
    go(window, &shell, cx, |window, cx| {
        assert_eq!(window.find("form-title").label(), Some("Which folders are in the tree"));
        window.press("escape", cx);
    });
    go(window, &shell, cx, |window, cx| window.click("create-root", cx));
    go(window, &shell, cx, |window, _| assert!(window.try_find("explorer").is_some()));
    assert!(bench.base.join("tree/worktree.json").exists());
}

#[gpui_kit::test]
fn the_systems_panels_give_what_was_chosen_to_the_window(cx: &mut TestAppContext) {
    use worktrail_gpui::keys::Operate;
    // A folder that is not a tree yet: project collections from disk, then the tree's folder again.
    let bench = Bench::new("smalls-panels");
    let outside = bench.base.join("outside/Πελάτης");
    std::fs::create_dir_all(&outside).unwrap();
    let (window, shell) = open(&bench, cx);
    settle(window, &shell, cx);
    go(window, &shell, cx, |window, cx| window.click("init-collections", cx));
    assert!(cx.did_prompt_for_paths());
    let chosen = outside.clone();
    cx.simulate_path_prompt_response(move |options| {
        assert!(options.directories && options.multiple && !options.files);
        Some(vec![chosen])
    });
    go(window, &shell, cx, |_, _| {});
    go(window, &shell, cx, |_, _| {});
    let roots = cx.update(|cx| shell.read(cx).model().view().roots.iter().map(|root| root.title.clone()).collect::<Vec<_>>());
    assert_eq!(roots, ["Πελάτης"], "a project collection from outside the tree");
    // File ▸ Add Project Collections From Disk… and the Explorer's "+": the same panel.
    // Added, the folders inside it are offered (the sheet of which are in the tree): not now.
    go(window, &shell, cx, |window, cx| {
        assert_eq!(window.find("form-title").label(), Some("Which folders are in the tree"));
        window.press("escape", cx);
    });
    {
        go(window, &shell, cx, |window, cx| window.dispatch_action(Box::new(Operate::of(ShortcutAction::AddTopFolders)), cx));
        assert!(cx.did_prompt_for_paths());
        cx.simulate_path_prompt_response(|_| None);
        go(window, &shell, cx, |_, _| {});
    }
    // File ▸ Open Tree Folder…: one folder, "Use This Folder"; a folder a cloud service syncs is asked about.
    let synced = bench.base.join("home/Library/CloudStorage/OneDrive-Work/tree");
    std::fs::create_dir_all(&synced).unwrap();
    go(window, &shell, cx, |window, cx| window.dispatch_action(Box::new(Operate::of(ShortcutAction::OpenTree)), cx));
    let path = synced.clone();
    cx.simulate_path_prompt_response(move |options| {
        assert!(options.directories && !options.multiple);
        assert_eq!(options.prompt.as_ref().map(|prompt| prompt.to_string()).as_deref(), Some("Use This Folder"));
        Some(vec![path])
    });
    go(window, &shell, cx, |_, _| {});
    go(window, &shell, cx, |window, cx| {
        assert!(window.find("confirmation-title").label().is_some_and(|said| said.contains("synced")), "{:?}", window.find("confirmation-title").label());
        window.press("escape", cx);
    });
    go(window, &shell, cx, |window, _| assert!(window.try_find("confirmation-title").is_none()));
    let root = cx.update(|cx| shell.read(cx).model().view().root_path.clone());
    assert!(!root.contains("CloudStorage"), "Escape keeps the tree's folder: {root}");
    // Return: "Use It Anyway".
    go(window, &shell, cx, |window, cx| window.dispatch_action(Box::new(Operate::of(ShortcutAction::OpenTree)), cx));
    let path = synced.clone();
    cx.simulate_path_prompt_response(move |_| Some(vec![path]));
    go(window, &shell, cx, |_, _| {});
    go(window, &shell, cx, |window, cx| window.press("enter", cx));
    go(window, &shell, cx, |_, _| {});
    let root = cx.update(|cx| shell.read(cx).model().view().root_path.clone());
    assert!(root.contains("CloudStorage"), "{root}");
}

#[test]
fn the_settings_chosen_with_the_open_panel_are_those_of_the_swift_app() {
    use worktrail_gpui::settings::path_kind;
    for key in ["WORKTRAIL_ROOT", "WORKTRAIL_MEETINGS_DIR"] {
        assert_eq!(path_kind(key).map(|(folders, _)| folders), Some(true), "{key}");
    }
    for key in ["WORKTRAIL_MAIL_COMMAND", "WORKTRAIL_STUDIO_COMMAND", "WORKTRAIL_SOFFICE_COMMAND", "WORKTRAIL_CMUX_COMMAND", "WORKTRAIL_HERDR_COMMAND", "WORKTRAIL_APP_NODE", "WORKTRAIL_APP_CLI", "WORKTRAIL_APP_AGENT", "WORKTRAIL_GHOSTTY_APP"] {
        assert_eq!(path_kind(key).map(|(folders, _)| folders), Some(false), "{key}");
    }
    for key in ["WORKTRAIL_CLAUDE_COMMAND", "WORKTRAIL_CLAUDE_MODEL", "WORKTRAIL_CLAUDE_TERMINAL", "TAVILY_API_KEY"] {
        assert!(path_kind(key).is_none(), "{key}");
    }
}
