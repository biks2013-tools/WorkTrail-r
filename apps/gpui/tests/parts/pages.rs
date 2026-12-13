//! The two pages of a node: the line above each, the address each opens at, and what the page of workstreams asks
//! of the application. The page itself is the engine's; a test speaks for it (`Shell::page_said`).

use super::*;
use serde_json::json;

fn go(window: WindowHandle<Root>, shell: &Entity<Shell>, cx: &mut TestAppContext, act: impl FnOnce(&mut gpui_kit::Window, &mut gpui_kit::App)) {
    cx.update_window(window.into(), |_, window, cx| act(window, cx)).unwrap();
    for _ in 0..4 {
        cx.run_until_parked();
        settle(window, shell, cx);
    }
}

fn said(window: WindowHandle<Root>, shell: &Entity<Shell>, cx: &mut TestAppContext, message: serde_json::Value) {
    cx.update(|cx| shell.update(cx, |shell, cx| shell.page_said(&message.to_string(), cx)));
    go(window, shell, cx, |_, _| {});
}

#[gpui_kit::test]
fn the_page_of_workstreams_is_answered_only_for_what_it_lists(cx: &mut TestAppContext) {
    let bench = Bench::new("workstreams-page");
    bench.run(&["init"]);
    let node = bench.node("/", "Case", "project");
    bench.run(&["email", "add", &format!("@{node}"), "m1"]);
    bench.run(&["email", "add", &format!("@{node}"), "m2"]);
    let (window, shell) = open(&bench, cx);
    settle(window, &shell, cx);
    go(window, &shell, cx, |window, cx| window.click(format!("node-{node}"), cx));
    go(window, &shell, cx, |window, cx| window.click("tab-workstreams", cx));
    let page = bench.run(&["workstream", "page", &format!("@{node}")]);
    let files: Vec<String> = page["files"].as_array().unwrap().iter().map(|file| file.as_str().unwrap().to_string()).collect();
    let versions: Vec<String> = page["versionIds"].as_array().unwrap().iter().map(|id| id.as_str().unwrap().to_string()).collect();
    let stream = page["streamIds"][0].as_str().unwrap().to_string();
    assert!(files.len() == 2 && versions.len() == 2);
    go(window, &shell, cx, |window, _| {
        assert_eq!(window.find("page-standing").label(), Some("Lines found by comparing the documents. Ask the assistant to name and group them."));
        assert!(window.try_find("page-export").is_none());
    });
    cx.update(|cx| assert_eq!(shell.read(cx).page_query().as_deref(), Some("")));
    let attachments = |cx: &mut TestAppContext| cx.update(|cx| shell.read(cx).model().view().attachments.clone());
    let _ = attachments;
    // A mark asked for a file the page lists: done, and the page is written again on the version.
    said(window, &shell, cx, json!({ "mark": [files[0]], "document": true, "version": versions[0] }));
    let listed = bench.run(&["attachment", "list", &format!("@{node}")]);
    let marked = |listed: &serde_json::Value, file: &str| listed.as_array().unwrap().iter().any(|one| one["file"] == file && one["document"] == true);
    assert!(marked(&listed, &files[0]), "{listed}");
    cx.update(|cx| assert_eq!(shell.read(cx).page_query(), Some(format!("v={}", versions[0]))));
    // One it does not list is nothing.
    said(window, &shell, cx, json!({ "mark": ["/etc/hosts"], "document": true }));
    said(window, &shell, cx, json!({ "archive": ["/etc/hosts"] }));
    // To History with earlier versions: asked first; Escape leaves them, Return moves them.
    let archived = |cx: &mut TestAppContext| bench_archived(&bench, &node, &files[1], cx);
    // (The system's alert: it answers Return and Escape whatever holds the keyboard, the page's view included.)
    said(window, &shell, cx, json!({ "archive": [files[1]], "versions": 1, "name": "plan.xlsx", "version": versions[1] }));
    assert_eq!(cx.pending_prompt().map(|(asked, _)| asked), Some("Move the 1 earlier version(s) of “plan.xlsx” to History?".to_string()));
    cx.simulate_prompt_answer("Cancel");
    go(window, &shell, cx, |_, _| {});
    assert!(!archived(cx));
    said(window, &shell, cx, json!({ "archive": [files[1]], "versions": 1, "name": "plan.xlsx", "version": versions[1] }));
    cx.simulate_prompt_answer("Move 1 File to History");
    go(window, &shell, cx, |_, _| {});
    assert!(archived(cx));
    said(window, &shell, cx, json!({ "unarchive": [files[1]] }));
    assert!(!archived(cx));
    // Hidden: the page's own switch is the application's; a workstream hidden, the page told it was done.
    said(window, &shell, cx, json!({ "showHidden": true }));
    cx.update(|cx| assert!(shell.read(cx).model().show_hidden()));
    said(window, &shell, cx, json!({ "hide": [stream], "on": true, "id": "r1" }));
    cx.update(|cx| assert_eq!(shell.read(cx).last_reply, Some(json!({ "id": "r1", "ok": true }))));
    said(window, &shell, cx, json!({ "hide": ["nothing-of-the-page"], "on": true, "id": "r2" }));
    cx.update(|cx| assert_eq!(shell.read(cx).last_reply, Some(json!({ "id": "r2", "ok": false }))));
    // Taller lanes: kept for the node, given back in the address; "Update" writes the page again.
    said(window, &shell, cx, json!({ "tall": [stream, "not-of-the-page"] }));
    go(window, &shell, cx, |window, cx| window.click("page-update", cx));
    cx.update(|cx| assert_eq!(shell.read(cx).page_query(), Some(format!("hidden=1&tall={stream}"))));
    // "Ask the Assistant…": shown, the request written and not sent.
    go(window, &shell, cx, |window, cx| window.click("page-ask", cx));
    cx.update(|cx| {
        assert_eq!(shell.read(cx).model().view().assistant_placement, worktrail_view::sheets::AssistantPlacement::Panel);
        assert!(shell.read(cx).desk_for_test().assistant().snapshot().draft.starts_with("Find the workstreams of this case"));
    });
    // An email a version came with: in Emails, chosen.
    said(window, &shell, cx, json!({ "email": "478e6fdafe" }));
    cx.update(|cx| {
        assert_eq!(shell.read(cx).model().view().tab, DetailTab::Emails);
        assert_eq!(shell.read(cx).chosen(), [format!("{}|478e6fdafe", shell.read(cx).model().view().emails[0].node)]);
    });
}

fn bench_archived(bench: &Bench, node: &str, file: &str, _: &mut TestAppContext) -> bool {
    bench.run(&["attachment", "list", &format!("@{node}")]).as_array().unwrap().iter().any(|one| one["file"] == file && one["archived"] == true)
}

#[gpui_kit::test]
fn the_narratives_line_and_its_email_over_the_page(cx: &mut TestAppContext) {
    let bench = Bench::new("story-page");
    bench.run(&["init"]);
    let node = bench.node("/", "Case", "project");
    bench.run(&["email", "add", &format!("@{node}"), "m1"]);
    bench.run(&["email", "add", &format!("@{node}"), "m2"]);
    let (window, shell) = open(&bench, cx);
    settle(window, &shell, cx);
    // What the user left of the page: the list of chapters and the language, in the address.
    cx.update(|cx| {
        let store = cx.global::<worktrail_gpui::keys::Keys>().store();
        worktrail_view::memory::Store::put(&*store, worktrail_view::workspace::STORY_NAV_KEY, worktrail_view::memory::StoredValue::Text("240:1".into())).unwrap();
        worktrail_view::memory::Store::put(&*store, worktrail_view::workspace::STORY_LANGUAGE_KEY, worktrail_view::memory::StoredValue::Text("el".into())).unwrap();
    });
    go(window, &shell, cx, |window, cx| window.click(format!("node-{node}"), cx));
    go(window, &shell, cx, |window, cx| window.click("tab-story", cx));
    cx.update(|cx| assert_eq!(shell.read(cx).page_query().as_deref(), Some("nav=240&closed=1&lang=el")));
    go(window, &shell, cx, |window, _| {
        assert!(window.find("page-standing").label().is_some_and(|label| !label.is_empty()));
        // Nothing written yet: nothing to export.
        assert_eq!(window.find("page-export").label(), Some("Export…"));
    });
    // "Ask the Assistant…" writes the narrative's request.
    go(window, &shell, cx, |window, cx| window.click("page-ask", cx));
    cx.update(|cx| assert!(!shell.read(cx).desk_for_test().assistant().snapshot().draft.is_empty()));
    // An email the page names: over the page, with its card, its place in the conversation, ← and →.
    let first = cx.update(|cx| shell.read(cx).model().view().emails.iter().find(|email| email.key == "478e6fdafe").map(|email| email.id()).unwrap());
    // (The page names only emails its chapters cite; this node's narrative has none, so the model is asked directly.)
    cx.update(|cx| shell.read(cx).model().show_story_email(&first));
    go(window, &shell, cx, |_, _| {});
    go(window, &shell, cx, |window, cx| {
        assert_eq!(window.find("story-place").label(), Some("1 of 2"));
        assert!(window.try_find("email-card").is_some());
        window.press("right", cx);
    });
    go(window, &shell, cx, |window, cx| {
        assert_eq!(window.find("story-place").label(), Some("2 of 2"));
        window.press("left", cx);
    });
    cx.update(|cx| assert_eq!(shell.read(cx).model().view().story_email, Some(first.clone())));
    // Escape closes it; "Show Among the Emails" goes to Emails with it chosen.
    go(window, &shell, cx, |window, cx| window.press("escape", cx));
    cx.update(|cx| assert_eq!(shell.read(cx).model().view().story_email, None));
    cx.update(|cx| shell.read(cx).model().show_story_email(&first));
    go(window, &shell, cx, |_, _| {});
    go(window, &shell, cx, |window, cx| window.click("story-among", cx));
    cx.update(|cx| {
        assert_eq!(shell.read(cx).model().view().tab, DetailTab::Emails);
        assert_eq!(shell.read(cx).chosen(), std::slice::from_ref(&first));
    });
    // One that is not among the emails.
    go(window, &shell, cx, |window, cx| window.click("tab-story", cx));
    cx.update(|cx| shell.read(cx).model().show_story_email("Case|gone"));
    go(window, &shell, cx, |_, _| {});
    go(window, &shell, cx, |window, cx| {
        assert_eq!(window.find("shown-title").label(), Some("No such email"));
        window.press("escape", cx);
    });
    // Export: refused while the narrative has no chapter; with one, one file at the place chosen.
    let to = bench.base.join("Case – Project Narrative.html");
    let file = to.to_string_lossy().into_owned();
    let (asked, held) = (file.clone(), shell.clone());
    let message = refused(window, &shell, cx, move |_, cx| held.update(cx, |shell, cx| shell.export_story_to(asked, false, cx)));
    assert_eq!(message, "\"Case\" has no story to export yet.");
    assert!(!to.exists());
    cx.update(|cx| shell.read(cx).model().dismiss_error());
    bench.run_with(&["story", "save", &format!("@{node}"), "-"], r#"{"chapter":{"id":"c1","title":"The offer","from":"2026-11-02","to":"2026-11-03","text":"The offer came [[email:478e6fdafe|here]]."}}"#);
    go(window, &shell, cx, |window, cx| window.click("page-update", cx));
    go(window, &shell, cx, |window, _| assert!(window.find("page-standing").label().is_some_and(|said| said.contains("1"))));
    // Export…: the system's save panel, named "<title> – Project Narrative.html"; the file goes where it is chosen.
    let _ = file;
    cx.update(|cx| cx.set_global(worktrail_gpui::shell::DryOpen::default()));
    go(window, &shell, cx, |window, cx| window.click("page-export", cx));
    let chosen = to.clone();
    cx.simulate_new_path_selection(move |_| Some(chosen));
    go(window, &shell, cx, |_, _| {});
    go(window, &shell, cx, |_, _| {});
    let written = std::fs::read_to_string(&to).unwrap();
    // Then shown in the Finder.
    let shown = cx.update(|cx| cx.global::<worktrail_gpui::shell::DryOpen>().0.lock().unwrap().pop());
    assert!(matches!(&shown, Some(worktrail_view::workspace::Open::Finder(path)) if path.ends_with("Project Narrative.html")), "{shown:?}");
    assert!(written.contains("The offer"));
    // The page names the email of its chapter: asked by the page, it is shown over it.
    said(window, &shell, cx, json!({ "email": "478e6fdafe" }));
    cx.update(|cx| assert_eq!(shell.read(cx).model().view().story_email, Some(first.clone())));
    go(window, &shell, cx, |window, cx| window.press("escape", cx));
    // A chapter that cites a file and a version: the right-click items of the page, its list of chapters, a
    // translation asked of the assistant, a version shown among the workstreams.
    let versions = bench.run(&["workstream", "page", &format!("@{node}")])["versionIds"].clone();
    let version = versions[0].as_str().unwrap().to_string();
    let chapter = json!({ "chapter": { "id": "c1", "title": "The offer", "from": "2026-11-02", "to": "2026-11-03", "text": format!("The offer came [[email:478e6fdafe|here]], with [[file:478e6fdafe/offer.pdf]] and [[version:{version}]].") } });
    bench.run_with(&["story", "save", &format!("@{node}"), "-"], &chapter.to_string());
    go(window, &shell, cx, |window, cx| window.click("page-update", cx));
    let page = bench.run(&["story", "page", &format!("@{node}")]);
    let file = page["files"].as_array().and_then(|files| files.iter().find(|one| one.as_str().is_some_and(|one| one.ends_with("offer.pdf")))).and_then(|one| one.as_str()).expect("the page lists the file").to_string();
    let reply = |cx: &mut TestAppContext| cx.update(|cx| shell.read(cx).last_reply.clone());
    let attachment = |_: &mut TestAppContext| bench.run(&["attachment", "list", &format!("@{node}")]).as_array().unwrap().iter().find(|one| one["file"] == file.as_str()).cloned().unwrap();
    let _ = cx;
    said(window, &shell, cx, json!({ "mark": [file], "document": true, "id": "m1" }));
    assert_eq!(reply(cx), Some(json!({ "id": "m1", "ok": true })));
    assert_eq!(attachment(cx)["document"], true);
    said(window, &shell, cx, json!({ "archive": [file], "on": true, "id": "a1" }));
    assert_eq!(reply(cx), Some(json!({ "id": "a1", "ok": true })));
    assert_eq!(attachment(cx)["archived"], true);
    said(window, &shell, cx, json!({ "archive": [file], "on": false, "id": "a2" }));
    said(window, &shell, cx, json!({ "documentHistory": [file], "on": true, "id": "d1" }));
    assert_eq!(reply(cx).map(|answer| answer["id"].clone()), Some(json!("d1")));
    said(window, &shell, cx, json!({ "hide": [version], "on": true, "id": "h1" }));
    assert_eq!(reply(cx), Some(json!({ "id": "h1", "ok": true })));
    said(window, &shell, cx, json!({ "hide": [version], "on": false, "id": "h2" }));
    // A file of another place is nothing.
    said(window, &shell, cx, json!({ "mark": ["/etc/hosts"], "document": true, "id": "m2" }));
    assert_eq!(reply(cx), Some(json!({ "id": "m2", "ok": false })));
    said(window, &shell, cx, json!({ "nav": { "width": 300, "closed": false } }));
    cx.update(|cx| assert_eq!(worktrail_view::memory::Store::text(&*cx.global::<worktrail_gpui::keys::Keys>().store(), worktrail_view::workspace::STORY_NAV_KEY).as_deref(), Some("300:0")));
    said(window, &shell, cx, json!({ "translate": "el" }));
    cx.update(|cx| assert!(shell.read(cx).desk_for_test().assistant().snapshot().draft.contains("Greek"), "{}", shell.read(cx).desk_for_test().assistant().snapshot().draft));
    said(window, &shell, cx, json!({ "version": version }));
    go(window, &shell, cx, |_, _| {});
    cx.update(|cx| {
        assert_eq!(shell.read(cx).model().view().tab, DetailTab::Workstreams);
        assert!(shell.read(cx).page_query().is_some_and(|query| query.starts_with(&format!("v={version}"))), "{:?}", shell.read(cx).page_query());
    });
    // From the page of workstreams: one with no earlier versions goes to History at once; a page's pictures that
    // cannot be drawn say why.
    let files: Vec<String> = bench.run(&["workstream", "page", &format!("@{node}")])["files"].as_array().unwrap().iter().map(|one| one.as_str().unwrap().to_string()).collect();
    said(window, &shell, cx, json!({ "archive": [files[1]], "version": version }));
    assert!(bench.run(&["attachment", "list", &format!("@{node}")]).as_array().unwrap().iter().any(|one| one["file"] == files[1].as_str() && one["archived"] == true));
    said(window, &shell, cx, json!({ "pictures": [{ "version": version, "page": 1 }], "id": "p1" }));
    assert_eq!(reply(cx).map(|answer| answer["id"].clone()), Some(json!("p1")));
}
