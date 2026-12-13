//! The words of the trash dialog and of the node's sections (upstream: `TrashRequest`, `DetailTab` in AppModel.swift).

use serde_json::json;
use worktrail_view::models::{SavedDocument, SavedEmail};
use worktrail_view::sheets::*;
use worktrail_view::workspace::gather_status;
use worktrail_view::commands::Step;

fn document(name: &str, location: &str) -> SavedDocument {
    serde_json::from_value(json!({ "node": "A", "name": name, "size": 1, "modified": "2026-11-02T09:15:00Z", "text": true, "file": format!("/t/A/{name}"), "location": location })).unwrap()
}

#[test]
fn the_trash_dialog_says_what_goes_and_what_stays() {
    let own = TrashRequest::Documents(vec![document("a.md", "documents")]);
    assert_eq!(own.title(), "Move “a.md” to the trash?");
    assert_eq!(own.message(), "It is moved to the tree's .trash folder, not erased.");
    assert_eq!(TrashRequest::Documents(vec![document("b.pdf", "attachment")]).message(), "It is an attachment of a saved email: the file goes to the tree's .trash folder, the email stays.");
    assert_eq!(TrashRequest::Documents(vec![document("c.txt", "folder")]).message(), "It is a file of the node's folder: it is moved to the tree's .trash folder, not erased.");
    let many: Vec<SavedDocument> = (1..=14).map(|n| document(&format!("d{n}.md"), if n == 3 { "attachment" } else { "documents" })).collect();
    let request = TrashRequest::Documents(many);
    assert_eq!(request.title(), "Move 14 documents to the trash?");
    let message = request.message();
    assert!(message.starts_with("• d1.md\n• d2.md\n") && message.contains("• d12.md\n…and 2 more\n\nThey are moved to the tree's .trash folder, not erased. Attachments go without their emails, which stay."), "{message}");
    assert!(!message.contains("d13.md"));
    let file = |name: &str| TrashFile { node: "A".into(), name: name.into(), file: format!("/t/{name}") };
    assert_eq!(TrashRequest::Attachments(vec![file("x.pdf")]).title(), "Move “x.pdf” to the trash?");
    assert!(TrashRequest::Attachments(vec![file("x.pdf")]).message().starts_with("The file goes to the tree's .trash folder"));
    assert_eq!(TrashRequest::Attachments(vec![file("x.pdf"), file("y.pdf")]).title(), "Move 2 attachments to the trash?");
    assert!(TrashRequest::Attachments(vec![file("x.pdf"), file("y.pdf")]).message().starts_with("The files go"));
    let email = |attachments: serde_json::Value| -> SavedEmail { serde_json::from_value(json!({ "node": "A", "key": "k", "subject": "Offer", "to": [], "cc": [], "folder": "/t/A/_emails/k", "body": "/t/A/_emails/k/body.txt", "attachments": attachments })).unwrap() };
    assert_eq!(TrashRequest::Email(Box::new(email(json!([])))).message(), "The saved copy goes to the tree's .trash folder. The mailbox is not touched.");
    assert_eq!(TrashRequest::Email(Box::new(email(json!([])))).title(), "Move “Offer” to the trash?");
}

#[test]
fn the_sections_have_their_names_and_a_hit_goes_to_its_section() {
    assert_eq!(DetailTab::ALL.len(), 9);
    assert_eq!(DetailTab::ALL.map(DetailTab::label), ["Notes", "Files", "Documents", "Meetings", "Emails", "Attachments", "References", "Workstreams", "Project Narrative"]);
    assert_eq!(DetailTab::Story.id(), "story");
    assert_eq!(DetailTab::default(), DetailTab::Notes);
    for (kind, tab) in [("note", DetailTab::Notes), ("document", DetailTab::Documents), ("file", DetailTab::Files), ("email", DetailTab::Emails), ("attachment", DetailTab::Attachments), ("meeting", DetailTab::Meetings), ("transcript", DetailTab::Meetings)] {
        assert_eq!(DetailTab::of_hit(kind), Some(tab));
    }
    assert_eq!(DetailTab::of_hit("title"), None);
}

#[test]
fn the_steps_of_a_run_on_the_mailbox_are_said_in_words() {
    let step = |step: &str, done, total| Step { step: step.to_string(), done, total };
    assert_eq!(gather_status(&step("folder", 0, 0)), "Reading the mailbox folder…");
    assert_eq!(gather_status(&step("find", 2, 9)), "Finding the emails in the mailbox… 2 of 9");
    assert_eq!(gather_status(&step("search", 1, 3)), "Looking for emails that were moved… 1 of 3");
    assert_eq!(gather_status(&step("save", 1, 3)), "Saving emails from the mailbox folder… 1 of 3");
    assert_eq!(gather_status(&step("save", 3, 3)), "Saved 3 email(s)");
    assert_eq!(gather_status(&step("move", 0, 4)), "Moving 4 email(s)…");
    assert_eq!(gather_status(&step("move", 4, 4)), "Moved 4 email(s)");
    assert_eq!(gather_status(&step("else", 1, 2)), "Working…");
}
