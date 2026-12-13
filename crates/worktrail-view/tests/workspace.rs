//! One window (upstream: AppModel.swift) on a real tree in a temporary folder: the real commands run in process,
//! and the typed models read what they answer. The mail command is upstream's stand-in, with its own mailbox.

mod common;

use common::{Bench, app};
use serde_json::json;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use worktrail_view::explorer;
use worktrail_view::models::*;
use worktrail_view::pages::{StoryRequest, story_request, workstream_request, WorkstreamRequest};
use worktrail_view::paste::ClipboardHolds;
use worktrail_view::sheets::*;
use worktrail_view::workspace::*;

struct Count(AtomicUsize);

impl Watcher for Count {
    fn changed(&self) {
        self.0.fetch_add(1, Ordering::SeqCst);
    }
}

fn item(window: &Workspace, id: &str) -> TreeItem {
    explorer::find(&window.view().roots, id).expect("the node is in the tree").clone()
}

#[test]
fn a_folder_that_is_no_tree_yet_says_so_and_becomes_one() {
    let app = app(Bench::bare("init"), &[]);
    let window = app.desk.model("w1");
    let seen = Arc::new(Count(AtomicUsize::new(0)));
    window.watch(seen.clone());
    window.start();
    let view = window.view();
    assert!(view.needs_init && view.needs_root.is_none() && view.error_message.is_none());
    // The tree cannot say where it is yet; the scan of the configured folder can.
    assert_eq!(view.root_path, app.bench.root);
    assert!(seen.0.load(Ordering::SeqCst) > 0);
    assert!(window.create_root());
    let view = window.view();
    assert!(!view.needs_init && view.roots.is_empty() && view.working == 0);
    assert_eq!(view.root_path, app.bench.root);
}

#[test]
fn without_a_folder_for_the_tree_the_window_asks_for_one_and_a_synced_one_waits_for_a_yes() {
    let app = app(Bench::rootless("root"), &[]);
    let window = app.desk.model("w1");
    window.start();
    let view = window.view();
    let message = view.needs_root.expect("the root is asked for");
    assert!(message.contains("WORKTRAIL_ROOT"), "{message}");
    assert!(view.error_message.is_none() && !view.needs_init);

    // A folder a cloud service syncs is not used before the user's yes: nothing is written.
    let home = "/Users/me";
    app.bench.forget();
    window.offer_root("/Users/me/Library/CloudStorage/OneDrive-Bank/Cases", home);
    assert_eq!(window.view().pending_root, Some(PendingRoot { path: "/Users/me/Library/CloudStorage/OneDrive-Bank/Cases".into(), service: "OneDrive".into() }));
    assert!(app.bench.asked().is_empty());
    assert!(!std::path::Path::new(&app.bench.home).join(".tool-agents/worktrail/.env").exists());
    window.cancel_pending();
    assert!(window.view().pending_root.is_none());

    // A plain folder is written to the tool's settings (in the bench's home) and shown; not a tree yet, so the
    // list of its folders opens.
    window.offer_root(&app.bench.root, home);
    assert_eq!(app.bench.asked()[0], format!("config set WORKTRAIL_ROOT {}", app.bench.root));
    let kept = std::fs::read_to_string(std::path::Path::new(&app.bench.home).join(".tool-agents/worktrail/.env")).unwrap();
    assert!(kept.contains(&format!("WORKTRAIL_ROOT={}", app.bench.root)), "{kept}");
    let view = window.view();
    assert!(view.needs_root.is_none() && view.needs_init);
    assert_eq!(view.sheet, Some(ActiveSheet::Adopt));
}

#[test]
fn a_node_is_added_selected_and_its_sections_are_read_each_on_its_own() {
    let app = app(Bench::new("node"), &[]);
    let window = app.desk.model("w1");
    window.start();
    assert!(window.add_node(None, "Bank", NodeKind::Folder, ""));
    let bank = window.view().roots[0].clone();
    assert!(window.add_node(Some(&bank), "Loan", NodeKind::Project, "active"));
    let view = window.view();
    let loan = view.roots[0].children[0].clone();
    // The new node is selected and its details are shown.
    assert_eq!(view.selection.as_deref(), Some(loan.id.as_str()));
    let detail = view.detail.expect("the node is shown");
    assert_eq!((detail.title.as_str(), detail.path.as_str(), detail.status.as_deref()), ("Loan", "Bank/Loan", Some("active")));
    // The meetings need a meetings folder, which this bench does not have: that part says so, and the others are
    // there all the same (the node, its notes, its lists).
    let problem = view.error_message.expect("the meetings could not be listed");
    assert!(problem.contains("WORKTRAIL_MEETINGS_DIR"), "{problem}");
    assert!(view.meetings.is_empty() && view.documents.is_empty() && view.files.is_empty());
    window.dismiss_error();

    // A note; the text goes as the command's input, never as an argument.
    app.bench.forget();
    assert!(window.add_note("Πρώτη σημείωση"));
    assert_eq!(app.bench.asked()[0], format!("note add @{} -", loan.id));
    assert!(window.view().notes.contains("Πρώτη σημείωση"));
    // Status and tags; a rename; the tree follows.
    assert!(window.set_node(&["--status".to_string(), "done".to_string(), "--tag".to_string(), "x".to_string()]));
    assert!(window.rename(&loan, "Loan 2026"));
    let view = window.view();
    assert_eq!(view.roots[0].children[0].title, "Loan 2026");
    assert_eq!(view.detail.as_ref().map(|detail| (detail.status.clone(), detail.tags.clone())), Some((Some("done".to_string()), vec!["x".to_string()])));
    // A change the tool refuses is shown, never swallowed, and the window reads again all the same.
    window.dismiss_error();
    assert!(!window.rename(&loan, ""));
    assert!(window.view().error_message.is_some());
    assert_eq!(window.view().working, 0);
}

#[test]
fn the_rows_follow_the_selection_the_keys_and_what_the_window_remembers() {
    let app = app(Bench::new("rows"), &[]);
    let a = app.bench.node("/", "A", "folder");
    let a1 = app.bench.node(&format!("@{a}"), "A1", "project");
    let a2 = app.bench.node(&format!("@{a}"), "A2", "project");
    let b = app.bench.node("/", "B", "folder");
    let window = app.desk.model("w1");
    window.start();
    let ids = |window: &Workspace| window.visible_rows().iter().map(|row| row.id()).collect::<Vec<_>>();
    assert_eq!(ids(&window), [a.clone(), a1.clone(), a2.clone(), b.clone()]);
    window.select(Some(&a));
    assert!(window.arrow(true));
    assert_eq!(ids(&window), [a.clone(), b.clone()]);
    assert!(!window.arrow(true), "left on a closed top node does nothing");
    // What is closed is remembered per tree folder: a new window (and a new start) finds it closed.
    let second = app.desk.model("w2");
    second.start();
    assert_eq!(ids(&second), [a.clone(), b.clone()]);
    assert!(window.arrow(false));
    window.select_node(1);
    assert_eq!(window.view().selection.as_deref(), Some(a1.as_str()));
    assert!(window.arrow(true));
    assert_eq!(window.view().selection.as_deref(), Some(a.as_str()));

    // Order: A2 before A1, by the menu and by a drag back.
    let node = item(&window, &a2);
    assert!(window.can_move(&node, -1) && !window.can_move(&node, 1));
    app.bench.forget();
    assert!(window.move_by(&node, -1));
    assert_eq!(app.bench.asked()[0], format!("node order @{a} @{a2} @{a1}"));
    assert_eq!(ids(&window), [a.clone(), a2.clone(), a1.clone(), b.clone()]);
    assert!(window.move_row(1, 3));
    assert_eq!(ids(&window), [a.clone(), a1.clone(), a2.clone(), b.clone()]);
    assert!(!window.move_row(1, 0), "a drop outside the stretch of its parent changes nothing");

    // Hiding the selected node's parent takes the selection away; Show Hidden is one for the application.
    window.select(Some(&a1));
    assert!(window.hide(&item(&window, &a), true));
    assert_eq!(window.view().selection, None);
    assert_eq!(ids(&window), std::slice::from_ref(&b));
    second.set_show_hidden(true);
    assert!(window.show_hidden());
    assert_eq!(ids(&window)[0], a);
    assert!(common::flag_of(&app.store, "view.showHidden"));
    // History: under its header, closed unless opened.
    assert!(window.archive(&item(&window, &b), true));
    assert_eq!(ids(&window).last().map(String::as_str), Some("history:"));
    window.set_history_open("", true);
    assert_eq!(ids(&window).last(), Some(&b));
    // To the trash after the user's yes; a selected node that goes is no longer selected.
    window.select(Some(&b));
    window.ask_removal(Some(item(&window, &b)));
    assert!(window.view().pending_removal.is_some());
    assert!(window.remove(&item(&window, &b)));
    let view = window.view();
    assert!(view.pending_removal.is_none() && view.selection.is_none() && view.detail.is_none());
    assert!(std::path::Path::new(&app.bench.root).join(".trash").exists());
}

#[test]
fn files_and_documents_are_changed_through_the_tool_and_grouped_by_node() {
    let app = app(Bench::new("docs"), &[]);
    let case = app.bench.node("/", "Case", "project");
    let sub = app.bench.node(&format!("@{case}"), "Sub", "topic");
    std::fs::write(format!("{}/Case/plan.txt", app.bench.root), "a plan").unwrap();
    std::fs::write(format!("{}/Case/Sub/inner.txt", app.bench.root), "inside").unwrap();
    let window = app.desk.model("w1");
    window.start();
    window.select(Some(&case));
    window.dismiss_error();
    let files = window.view().files;
    let plan = files.iter().find(|file| file.name == "plan.txt").expect("the file is listed").clone();
    assert!(window.mark(std::slice::from_ref(&plan), Some(FileRole::Document)));
    let view = window.view();
    assert_eq!(view.files.iter().find(|file| file.name == "plan.txt").unwrap().role, Some(FileRole::Document));
    let marked = view.documents.iter().find(|document| document.name == "plan.txt").expect("it is a document now").clone();
    assert!(marked.is_own_file());
    // From the document to what it is: the Files tab, that file.
    window.show_source(&marked);
    let view = window.view();
    assert_eq!((view.tab, view.file_to_show.as_deref()), (DetailTab::Files, Some(marked.file.as_str())));
    window.shown_asked();

    // Folders of files, a move, a rename, hiding.
    assert!(window.make_folder("Drafts"));
    assert!(window.move_files(std::slice::from_ref(&plan.path), "Drafts"));
    let moved = window.view().files.iter().find(|file| file.name == "plan.txt").unwrap().clone();
    assert_eq!(moved.path, "Drafts/plan.txt");
    assert!(window.rename_file(&moved, "plan-v2.txt"));
    assert!(window.hide_files(&[window.view().files.iter().find(|file| file.name == "plan-v2.txt").unwrap().clone()], true));

    // A new Office document, folders of documents, History, a line of versions.
    let first = window.new_document(&format!("@{case}"), "Offer v1.docx").expect("made");
    let second = window.new_document(&format!("@{case}"), "Offer v2.docx").expect("made");
    assert!(std::path::Path::new(&first).exists() && std::path::Path::new(&second).exists());
    assert_eq!(window.new_document(&format!("@{case}"), "Offer v1.docx"), None, "a taken name is refused");
    assert!(window.view().error_message.is_some());
    window.dismiss_error();
    assert!(window.add_document_folder(&format!("@{case}"), "Contracts/2026"));
    let folders = window.view().document_folders;
    assert_eq!(folders.iter().map(|folder| folder.path.as_str()).collect::<Vec<_>>(), ["Contracts", "Contracts/2026"]);
    let documents = window.view().documents;
    let v1 = documents.iter().find(|document| document.name == "Offer v1.docx").unwrap().clone();
    let v2 = documents.iter().find(|document| document.name == "Offer v2.docx").unwrap().clone();
    assert!(window.move_documents(std::slice::from_ref(&v1), Some("Contracts/2026")));
    let v1 = window.view().documents.iter().find(|document| document.name == "Offer v1.docx").unwrap().clone();
    assert_eq!(v1.folder.as_deref(), Some("Contracts/2026"));
    assert!(window.link_versions(&[v1.clone(), v2.clone()]));
    let linked = window.view().documents;
    let v2 = linked.iter().find(|document| document.name == "Offer v2.docx").unwrap().clone();
    assert_eq!(v2.version.as_ref().map(|version| (version.number, version.of)), Some((2, 2)));
    assert_eq!(v2.line(&linked).iter().map(|document| document.name.as_str()).collect::<Vec<_>>(), ["Offer v1.docx", "Offer v2.docx"]);
    let changes = window.version_changes(&v2, &[], &[], false, None).expect("compared");
    assert!(changes.against.is_some());
    assert!(window.archive_documents(std::slice::from_ref(&v2), true));
    assert!(window.view().documents.iter().find(|document| document.name == "Offer v2.docx").unwrap().is_archived());

    // With the nodes inside shown, a change of documents of two nodes is one command for each node.
    let inner = app.bench.ok(&["doc", "new", &format!("@{sub}"), "Inner.docx"])["file"].as_str().unwrap().to_string();
    window.set_include_subnodes(true);
    let both: Vec<SavedDocument> = window.view().documents.into_iter().filter(|document| document.name == "Offer v1.docx" || document.file == inner).collect();
    assert_eq!(both.len(), 2);
    app.bench.forget();
    window.ask_trash(TrashRequest::Documents(both.clone()));
    assert_eq!(window.view().pending_trash.as_ref().map(TrashRequest::title).as_deref(), Some("Move 2 documents to the trash?"));
    assert!(window.trash(&TrashRequest::Documents(both)));
    let removes: Vec<String> = app.bench.asked().into_iter().filter(|line| line.starts_with("doc remove")).collect();
    assert_eq!(removes.len(), 2, "{removes:?}");
    assert!(removes.iter().all(|line| line.ends_with("--confirm")));
    assert!(window.view().pending_trash.is_none());
    assert!(!std::path::Path::new(&inner).exists() && std::path::Path::new(&app.bench.root).join(".trash").exists());

    // References and search; a hit opens its node on its tab.
    window.select(Some(&case));
    assert!(window.add_reference(&item(&window, &sub), "see also"));
    assert_eq!(window.view().detail.unwrap().references.outgoing.len(), 1);
    assert!(window.remove_reference(&sub));
    assert!(window.add_note("the quarterly figures"));
    window.set_search("   ", false);
    window.run_search();
    assert!(window.view().hits.is_none());
    window.set_search(" quarterly ", false);
    window.run_search();
    let hits = window.view().hits.expect("searched");
    let hit = hits.iter().find(|hit| hit.r#type == "note").expect("the note is found").clone();
    window.select(Some(&sub));
    window.open_hit(&hit);
    let view = window.view();
    assert_eq!((view.selection.as_deref(), view.tab, view.hits.is_none(), view.search_text.as_str()), (Some(case.as_str()), DetailTab::Notes, true, ""));
}

#[test]
fn what_the_clipboard_holds_is_pasted_as_copies_and_nothing_is_replaced() {
    let app = app(Bench::new("paste"), &[]);
    let case = app.bench.node("/", "Case", "project");
    let window = app.desk.model("w1");
    window.start();
    window.select(Some(&case));
    let zone = jiff::tz::TimeZone::UTC;
    let now = jiff::Timestamp::from_second(1_800_000_000).unwrap();
    let temporary = app.bench.base.join("paste-1");
    // Nothing to paste: said, and nothing asked of the tool.
    app.bench.forget();
    assert!(!window.paste_into_files("", &ClipboardHolds { files: vec![], png: None, text: None }, &temporary, now, &zone));
    assert!(window.view().error_message.unwrap().starts_with("The clipboard holds nothing to paste here"));
    assert!(app.bench.asked().is_empty());
    // Text becomes a file with a dated name, copied into the node; the temporary folder is gone after.
    let holds = ClipboardHolds { files: vec![], png: None, text: Some("γεια".to_string()) };
    assert!(window.paste_into_files("", &holds, &temporary, now, &zone));
    assert!(!temporary.exists());
    let pasted: Vec<String> = window.view().files.iter().map(|file| file.name.clone()).filter(|name| name.starts_with("Pasted text")).collect();
    assert_eq!(pasted, ["Pasted text 2027-01-15 08.00.00.txt"]);
    // The same again keeps both; a copied file goes among the documents, in a folder of them, and its source stays.
    assert!(window.paste_into_files("", &holds, &app.bench.base.join("paste-2"), now, &zone));
    assert_eq!(window.view().files.iter().filter(|file| file.name.starts_with("Pasted text")).count(), 2);
    let outside = app.bench.base.join("report.txt");
    std::fs::write(&outside, "from outside").unwrap();
    window.add_document_folder(&format!("@{case}"), "In");
    assert!(window.paste_into_documents(&format!("@{case}"), "In", &ClipboardHolds { files: vec![outside.clone()], png: None, text: Some("ignored".into()) }, &app.bench.base.join("paste-3"), now, &zone));
    let document = window.view().documents.into_iter().find(|document| document.name == "report.txt").expect("it is a document");
    assert_eq!(document.folder.as_deref(), Some("In"));
    assert!(outside.exists());
}

#[test]
fn emails_are_saved_listed_filed_and_trashed_through_the_stand_in_mailbox() {
    let app = app(Bench::new("mail"), &[]);
    let case = app.bench.node("/", "Mail", "project");
    let window = &app.desk.model("w1");
    window.start();
    window.select(Some(&case));
    window.dismiss_error();
    let target = item(window, &case);
    let found = window.search_mailbox("Προσφορά", &target).expect("the mailbox answers");
    assert_eq!(found.len(), 2);
    let peek = window.peek_mailbox("m1").expect("peeked");
    assert_eq!(peek.subject, "Προσφορά: φάση 1");
    let steps = std::sync::Mutex::new(Vec::new());
    assert!(window.add_emails(&["m1".to_string(), "m2".to_string()], &target, false, true, "", &|done| steps.lock().unwrap().push(done)));
    assert_eq!(*steps.lock().unwrap(), [0, 1, 2]);
    let view = window.view();
    // Newest first.
    assert_eq!(view.emails.iter().map(|email| email.subject.as_str()).collect::<Vec<_>>(), ["RE: Προσφορά: φάση 1", "Προσφορά: φάση 1"]);
    assert_eq!(view.attachments.iter().map(|attachment| attachment.name.as_str()).collect::<Vec<_>>(), ["offer.pdf", "plan.xlsx"]);
    assert_eq!(view.detail.as_ref().map(|detail| detail.id.as_str()), Some(case.as_str()));
    let offer = view.attachments[0].clone();
    let first = view.emails[1].clone();

    // An attachment is marked only when the list holds it: a file named from elsewhere asks nothing of the tool.
    app.bench.forget();
    assert!(!window.mark_attachments(&["/etc/passwd".to_string()], true));
    assert!(!window.archive_attachments(&["/etc/passwd".to_string()], true));
    assert!(app.bench.asked().is_empty());
    assert!(window.mark_attachments(std::slice::from_ref(&offer.file), true));
    assert!(window.view().attachments[0].is_document());
    assert!(window.view().documents.iter().any(|document| document.is_attachment() && document.file == offer.file));
    window.show_email_of(&offer);
    assert_eq!((window.view().tab, window.view().email_to_show), (DetailTab::Emails, Some(first.id())));

    // The user's folders for emails; an open folder stays open under its new name.
    assert!(window.add_mail_folder("Offers", std::slice::from_ref(&first), &[]));
    assert_eq!(window.view().mail_folders.iter().map(|folder| folder.name.as_str()).collect::<Vec<_>>(), ["Offers"]);
    assert_eq!(window.view().emails[1].mail_folder.as_deref(), Some("Offers"));
    let open_key = format!("view.mailfolders.open.{case}");
    common::put_list(&app.store, &open_key, &["Offers"]);
    assert!(window.rename_mail_folder("Offers", "Προσφορές"));
    assert_eq!(common::list_of(&app.store, &open_key), ["Προσφορές"]);
    assert!(window.move_emails(std::slice::from_ref(&first), None));
    assert!(window.remove_mail_folder("Προσφορές"));

    // Hidden emails: an email the narrative names is shown by turning Show Hidden on.
    assert!(window.hide_emails(&[window.view().emails[0].clone()], true));
    let hidden = window.view().emails[0].clone();
    assert!(hidden.is_hidden() && !window.show_hidden());
    window.reveal_email(&hidden.id());
    assert!(window.show_hidden());

    // Disclaimers are looked for per node, and nothing to cut asks nothing.
    let found = window.find_disclaimers(&window.view().emails).expect("looked");
    assert_eq!(found.len(), 2);
    app.bench.forget();
    assert!(window.remove_disclaimers(&[(first.clone(), "h".to_string(), vec![])]));
    assert!(!app.bench.asked().iter().any(|line| line.starts_with("email clean")));

    // The node's mailbox folder, what would be gathered into it (one run on the mailbox at a time), the progress.
    assert_eq!(window.set_mailbox_folder(Some("Inbox/Project X"), &case), None);
    assert!(window.set_mailbox_folder(Some("No/Such/Folder"), &case).is_some());
    assert!(window.mailbox_folders().expect("listed").iter().any(|folder| folder.path == "Inbox/Project X"));
    let plan = window.gather_plan().expect("planned");
    assert_eq!(plan.folder, "Inbox/Project X");
    assert_eq!(plan.to_move.len(), 2);
    assert!(window.view().gathering.is_none() && window.view().working == 0);
    window.gather_mail(&[plan.to_move[0].key.clone()]);
    assert_eq!(window.gather_plan().expect("planned").to_move.len(), 1);
    let collected = window.collect_mail(false).expect("read");
    assert_eq!(collected.folder, "Inbox/Project X");
    assert!(window.mark_mail_checked());

    // To the trash: the saved copy and its attachments, after the dialog; the mailbox is not touched.
    let request = TrashRequest::Email(Box::new(first.clone()));
    assert_eq!(request.message(), "The saved copy and its 2 attachment(s) go to the tree's .trash folder. The mailbox is not touched.");
    let calls = std::fs::read_to_string(app.bench.base.join("mail/calls.log")).unwrap();
    assert!(window.trash(&request));
    assert_eq!(window.view().emails.len(), 1);
    assert_eq!(std::fs::read_to_string(app.bench.base.join("mail/calls.log")).unwrap(), calls, "removing a saved email asks nothing of the mailbox");
}

#[test]
fn the_two_pages_are_written_and_answered_only_for_what_they_list() {
    let app = app(Bench::new("pages"), &[]);
    let case = app.bench.node("/", "Mail", "project");
    app.bench.ok(&["email", "add", &format!("@{case}"), "m1"]);
    let window = app.desk.model("w1");
    window.start();
    window.select(Some(&case));
    window.dismiss_error();
    let offer = window.view().attachments[0].clone();

    // While nothing is written the page lists nothing, so it can ask for nothing.
    let empty = window.story_page().expect("written");
    assert!(std::path::Path::new(&empty.file).starts_with(&app.bench.home), "the page is in the tool's folder, not the tree");
    assert!(!empty.written && empty.files.is_empty() && empty.emails.is_empty() && empty.versions.is_empty());
    assert_eq!(empty.coverage.emails, 1);
    // A chapter that cites the email and its attachment (as the assistant saves one).
    let key = window.view().emails[0].key.clone();
    let chapter = json!({ "title": "Mail so far", "chapter": { "id": "offer", "title": "The offer", "from": "2026-11-02", "to": "2026-11-02", "text": format!("The supplier sent [[email:{key}|the first offer]] with [[file:{key}/offer.pdf|its PDF]].") } });
    std::fs::write(app.bench.base.join("chapter.json"), chapter.to_string()).unwrap();
    app.bench.ok(&["story", "save", &format!("@{case}"), &app.bench.base.join("chapter.json").to_string_lossy()]);
    let story = window.story_page().expect("written");
    assert!(story.written && story.files.contains(&offer.file) && story.emails == [key], "{story:?} {}", offer.file);
    assert_eq!(story.chapters.iter().map(|chapter| chapter.title.as_str()).collect::<Vec<_>>(), ["The offer"]);
    let ask = |value: serde_json::Value| value.as_object().unwrap().clone();
    // A listed file is marked, and the page is told; one that is not listed is answered "not done" and the tool is
    // asked nothing.
    let (reply, open) = window.answer_story(story_request(&ask(json!({ "mark": [offer.file], "document": true, "id": "r1" })), &story));
    assert_eq!((reply, open), (Some(json!({ "id": "r1", "ok": true })), None));
    assert!(window.view().attachments[0].is_document());
    app.bench.forget();
    let (reply, _) = window.answer_story(story_request(&ask(json!({ "mark": ["/etc/passwd"], "document": true, "id": "r2" })), &story));
    assert_eq!(reply, Some(json!({ "id": "r2", "ok": false })));
    let (reply, _) = window.answer_story(story_request(&ask(json!({ "hide": ["nope"], "on": true, "id": "r3" })), &story));
    assert_eq!(reply, Some(json!({ "id": "r3", "ok": false })));
    assert!(app.bench.asked().is_empty());
    // An email is shown over the page; a file is opened by the application, only a listed one.
    let key = story.emails[0].clone();
    window.answer_story(story_request(&ask(json!({ "email": key })), &story));
    assert_eq!(window.view().story_email, Some(format!("{}|{key}", story.node)));
    assert_eq!(window.view().tab, DetailTab::Notes, "the reader stays on the page");
    assert_eq!(window.answer_story(story_request(&ask(json!({ "open": offer.file })), &story)).1, Some(Open::File(offer.file.clone())));
    assert_eq!(window.answer_story(story_request(&ask(json!({ "open": "/etc/passwd" })), &story)), (None, None));
    assert_eq!(story_request(&ask(json!({ "open": "/etc/passwd" })), &story), StoryRequest::Nothing);
    // The reader's language is the application's memory.
    window.answer_story(story_request(&ask(json!({ "language": "el" })), &story));
    assert_eq!(common::text_of(&app.store, STORY_LANGUAGE_KEY).as_deref(), Some("el"));
    window.answer_story(story_request(&ask(json!({ "nav": { "width": 9999, "closed": false } })), &story));
    assert_eq!(common::text_of(&app.store, STORY_NAV_KEY).as_deref(), Some("600:0"));

    let streams = window.workstream_page().expect("written");
    assert!(std::path::Path::new(&streams.file).starts_with(&app.bench.home));
    assert!(streams.files.contains(&offer.file));
    assert_eq!(workstream_request(&ask(json!({ "open": offer.file })), &streams), WorkstreamRequest::OpenFile(offer.file.clone()));
    assert_eq!(workstream_request(&ask(json!({ "archive": ["/etc/passwd"] })), &streams), WorkstreamRequest::Nothing);
    // The narrative as one file to carry away, where the user chose.
    let to = app.bench.base.join("story.html");
    let exported = window.export_story(&to.to_string_lossy(), Some("en")).expect("written");
    assert_eq!(exported.file, to.to_string_lossy());
    // Links read in emails: only addresses of the web and of mail are given to the system.
    assert_eq!(window.open_link(Some("https://example.com/m1")), Some(Open::Link("https://example.com/m1".into())));
    assert_eq!(window.open_link(Some("javascript:alert(1)")), None);
    assert!(window.view().error_message.unwrap().contains("was not opened"));
}

#[test]
fn project_collections_from_elsewhere_are_added_one_by_one_and_folders_become_nodes() {
    let app = app(Bench::new("top"), &[]);
    let window = app.desk.model("w1");
    window.start();
    let outside = app.bench.base.join("Elsewhere");
    std::fs::create_dir_all(outside.join("Deal")).unwrap();
    let good = outside.to_string_lossy().into_owned();
    let home = app.bench.home.clone();
    // A synced one among them: all wait for the user's yes, and nothing is added.
    let synced = format!("{home}/Dropbox/Cases");
    window.offer_top_folders(&[good.clone(), synced.clone()], &home);
    assert_eq!(window.view().pending_top, Some(PendingTop { paths: vec![good.clone(), synced.clone()], synced: vec![format!("{synced} (Dropbox)")] }));
    assert!(window.view().roots.is_empty());
    window.cancel_pending();
    // One that cannot be added does not stop the others; what went wrong is shown and the folder list opens.
    window.offer_top_folders(&[format!("{}/missing", app.bench.base.display()), good.clone()], &home);
    let view = window.view();
    assert_eq!(view.roots.iter().map(|root| (root.title.as_str(), root.is_external())).collect::<Vec<_>>(), [("Elsewhere", true)]);
    assert!(view.error_message.is_some() && view.pending_top.is_none());
    assert_eq!(view.sheet, Some(ActiveSheet::Adopt));
    assert_eq!(window.folder(&view.roots[0]), good);
    // Folders under it become nodes; a node leaves the tree and its folder stays.
    let scan = window.scan(None, 3).expect("scanned");
    assert_eq!(scan.folder, app.bench.root);
    // A folder is named as the scan names it: by its path in the tree.
    let found = scan.children[0].children[0].clone();
    assert_eq!((found.path.as_str(), found.dir.as_str()), ("Elsewhere/Deal", format!("{good}/Deal").as_str()));
    assert!(window.adopt(&[(found.path, NodeKind::Project)]), "{:?}", window.view().error_message);
    let deal = window.view().roots[0].children[0].clone();
    assert_eq!(deal.title, "Deal");
    window.select(Some(&deal.id));
    assert!(window.apply_folders(&[], &[(deal.id.clone(), false)]));
    let view = window.view();
    assert!(view.roots[0].children.is_empty() && view.selection.is_none());
    assert!(outside.join("Deal").is_dir());
    // What was changed outside is found and shown.
    std::fs::create_dir_all(outside.join("New")).unwrap();
    window.update_from_disk(None);
    assert!(matches!(window.view().sheet, Some(ActiveSheet::Updated(_))));
    assert!(window.remove_top_folder(&window.view().roots[0]));
    assert!(window.view().roots.is_empty() && outside.is_dir());
}

#[test]
fn the_users_prompts_are_read_and_changed_and_every_window_hears_it() {
    let app = app(Bench::new("prompts"), &[]);
    let case = app.bench.node("/", "Case", "project");
    let window = app.desk.model("w1");
    window.start();
    let node = item(&window, &case);
    let before = app.desk.prompts_edition();
    let list = window.change_prompts("add", Some(&node), &["weekly".to_string(), "Weekly update".to_string(), "-".to_string()], Some("Write the weekly update of this project.")).expect("added");
    assert_eq!(app.desk.prompts_edition(), before + 1);
    let own = list.prompts.iter().find(|prompt| prompt.name == "weekly").expect("it is there");
    assert_eq!((own.title.as_str(), own.text.as_str()), ("Weekly update", "Write the weekly update of this project."));
    assert!(window.prompts(Some(&node)).expect("listed").offered(true).iter().any(|prompt| prompt.name == "weekly"));
    assert!(!window.prompts(None).expect("listed").prompts.iter().any(|prompt| prompt.name == "weekly"));
    assert!(window.change_prompts("remove", Some(&node), &["nope".to_string()], None).is_err());
    assert_eq!(app.desk.prompts_edition(), before + 1, "a refused change is no edition");
}

/// Upstream's `aCLIErrorKeepsItsKindAndMessage` and `progressLinesAreToldAndTheRestIsKept`, at the door the view
/// uses: an error of a command comes back with its kind and message, and the steps of a long command are told to
/// the listener while its answer is kept whole.
#[test]
fn a_commands_error_keeps_its_kind_and_its_steps_are_told() {
    use worktrail_view::commands::{Call, Commands, Step};
    let bench = Bench::new("door");
    let error = bench.run(&Call::new(["node", "show", "nowhere"])).unwrap_err();
    assert_eq!(error.kind, "not-found");
    assert!(error.message.contains("nowhere"), "{}", error.message);
    let error = bench.run(&Call::new(["no", "such", "command"])).unwrap_err();
    assert_eq!(error.kind, "usage");
    // "-" with no input given is an error, never a read of the process's own input.
    let case = bench.node("/", "Mail", "project");
    assert_eq!(bench.run(&Call::new(["note", "add", &format!("@{case}"), "-"])).unwrap_err().kind, "usage");

    bench.ok(&["email", "add", &format!("@{case}"), "m1"]);
    bench.ok(&["email", "add", &format!("@{case}"), "m2"]);
    bench.ok(&["email", "inbox", &format!("@{case}"), "--set", "Inbox/Project X"]);
    let steps = Arc::new(std::sync::Mutex::new(Vec::<Step>::new()));
    let heard = steps.clone();
    let call = Call::new(["email", "gather", &format!("@{case}"), "--confirm", "--progress"]).told(Arc::new(move |step| heard.lock().unwrap().push(step)));
    let answer: GatherAnswer = worktrail_view::commands::read(&bench, &call).expect("the answer is whole");
    let steps = steps.lock().unwrap();
    assert!(!steps.is_empty());
    assert!(steps.iter().all(|step| step.done <= step.total && !step.step.is_empty()), "{steps:?}");
    assert_eq!(answer.moved.len(), 2);
    assert_eq!(steps.last().map(|step| (step.done, step.total)), Some((2, 2)), "{steps:?}");
    // Without a listener the same command says nothing anywhere and answers the same way.
    assert!(bench.run(&Call::new(["email", "gather", &format!("@{case}"), "--progress"])).is_ok());
}

#[test]
fn a_part_that_fails_leaves_the_others_and_an_answer_for_a_node_the_user_left_is_not_shown() {
    let app = app(Bench::with_meetings("parts"), &[]);
    let a = app.bench.node("/", "A", "project");
    let b = app.bench.node("/", "B", "project");
    std::fs::write(format!("{}/A/a.txt", app.bench.root), "a").unwrap();
    app.bench.ok(&["note", "add", &format!("@{a}"), "a note of A"]);
    let window = app.desk.model("w1");
    window.start();
    // One of the ten parts cannot be read: its reason is shown, and the node, its notes and its files are there.
    app.bench.fail("doc list", "the documents are broken");
    window.select(Some(&a));
    let view = window.view();
    assert_eq!(view.error_message.as_deref(), Some("the documents are broken"));
    assert_eq!(view.detail.as_ref().map(|detail| detail.title.as_str()), Some("A"));
    assert!(view.notes.contains("a note of A") && view.files.iter().any(|file| file.name == "a.txt") && view.documents.is_empty());
    assert_eq!(view.working, 0);
    window.dismiss_error();
    app.bench.failing.lock().unwrap().clear();

    // While B's details are being read the user goes back to A: B's answer, which comes later, is not shown.
    let again = window.clone();
    let back = a.clone();
    app.bench.during(&format!("node show @{b}"), Box::new(move |_, _| {
        again.select(Some(&back));
        None
    }));
    window.select(Some(&b));
    let view = window.view();
    assert_eq!(view.selection.as_deref(), Some(a.as_str()));
    assert_eq!(view.detail.as_ref().map(|detail| detail.title.as_str()), Some("A"));
    assert!(view.notes.contains("a note of A") && view.files.iter().any(|file| file.name == "a.txt"));
    assert_eq!(view.working, 0);
}

#[test]
fn one_run_on_the_mailbox_at_a_time_and_what_could_not_be_saved_is_said() {
    use worktrail_view::commands::{Commands, Step};
    let step = |step: &str, done: usize, total: usize| gather_status(&Step { step: step.to_string(), done, total });
    assert_eq!(step("folder", 0, 0), "Reading the mailbox folder…");
    assert_eq!(step("find", 2, 5), "Finding the emails in the mailbox… 2 of 5");
    assert_eq!(step("search", 1, 3), "Looking for emails that were moved… 1 of 3");
    assert_eq!((step("save", 1, 3), step("save", 3, 3)), ("Saving emails from the mailbox folder… 1 of 3".to_string(), "Saved 3 email(s)".to_string()));
    assert_eq!((step("move", 0, 2), step("move", 2, 2)), ("Moving 2 email(s)…".to_string(), "Moved 2 email(s)".to_string()));
    assert_eq!(step("something new", 1, 2), "Working…");

    let app = app(Bench::with_meetings("runs"), &[]);
    let case = app.bench.node("/", "Mail", "project");
    app.bench.ok(&["email", "add", &format!("@{case}"), "m1"]);
    app.bench.ok(&["email", "inbox", &format!("@{case}"), "--set", "Inbox/Project X"]);
    let window = app.desk.model("w1");
    window.start();
    window.select(Some(&case));
    window.dismiss_error();
    // While a run reads the mailbox, a second one (the button pressed again, the other sheet) is not started, and
    // the window says what the first is doing.
    let again = window.clone();
    let seen = Arc::new(std::sync::Mutex::new(None));
    let kept = seen.clone();
    app.bench.during("email gather", Box::new(move |_, _| {
        *kept.lock().unwrap() = Some((again.gather_plan().is_none(), again.collect_mail(false).is_none(), again.view().gathering));
        None
    }));
    app.bench.forget();
    assert!(window.gather_plan().is_some());
    assert_eq!(*seen.lock().unwrap(), Some((true, true, Some("Reading the mailbox folder…".to_string()))));
    assert_eq!(app.bench.asked().iter().filter(|line| line.starts_with("email gather") || line.starts_with("email collect")).count(), 1);
    assert!(window.view().gathering.is_none() && window.view().error_message.is_none());

    // The tool saved what it could and names the rest: the window shows them, with the reason of each.
    app.bench.during("email collect", Box::new(|bench, call| {
        let mut answer = bench.run(call).expect("collected");
        answer["failed"] = json!([{ "id": "m9", "key": "0000000000", "subject": "Lost on the way", "hasAttachments": false, "meetingRequest": false, "error": "The mailbox did not answer." }]);
        Some(Ok(answer))
    }));
    let collected = window.collect_mail(true).expect("answered");
    assert_eq!(collected.failed.len(), 1);
    let said = window.view().error_message.expect("said");
    assert_eq!(said, "1 email(s) could not be saved:\n• Lost on the way: The mailbox did not answer.");
    assert!(window.view().gathering.is_none());
}

#[test]
fn the_view_models_can_be_given_to_another_thread() {
    fn check<T: Send + Sync>() {}
    check::<Workspace>();
    check::<worktrail_view::desk::Desk>();
    check::<worktrail_view::assistant::talks::Talks>();
    check::<worktrail_view::worker::Worker>();
}

#[test]
fn a_setting_the_tool_cannot_work_without_is_said_apart_and_goes_when_it_is_right() {
    let bench = Bench::bare("config-error");
    bench.during("tree", Box::new(|_, _| Some(Err(worktrail_view::commands::Error::new("config", "WORKTRAIL_MEETINGS_DIR is not set")))));
    let app = app(bench, &[]);
    let window = app.desk.model("w1");
    window.start();
    let view = window.view();
    assert_eq!(view.config_error.as_deref(), Some("WORKTRAIL_MEETINGS_DIR is not set"));
    assert!(view.error_message.is_none() && view.needs_root.is_none());
    // Tried again with the setting right: the screen goes.
    window.start();
    assert!(window.view().config_error.is_none());
}

#[test]
fn cmux_opens_a_folder_only_by_the_command_the_settings_name() {
    let bench = Bench::bare("cmux");
    let app = app(bench, &[]);
    let window = app.desk.model("w1");
    window.start();
    assert_eq!(window.open_in_cmux(Some("/somewhere")), None);
    assert!(window.view().error_message.is_some_and(|message| message.starts_with("WORKTRAIL_CMUX_COMMAND is not set")));
    assert_eq!(window.open_in_cmux(None), None);
}
