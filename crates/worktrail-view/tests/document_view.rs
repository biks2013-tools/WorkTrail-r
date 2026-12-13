//! Carried from app/Tests/WorktreeKitTests/WorktreeKitTests.swift (DocumentViewTests: the assistant's view,
//! MailSelectionTests), and edge cases checked against the Swift code.

use worktrail_view::document_view::{DocumentView, MailSelection, MailSelectionMessage, Place};

#[test]
fn a_page_goes_to_the_assistant_with_its_number_and_text() {
    let view = DocumentView::new("documents", "plan.pdf", "/x/plan.pdf", Place::page(3, 12, "a".repeat(7000)));
    let json = view.json();
    assert_eq!(json.get("page").and_then(|v| v.as_i64()), Some(3));
    assert_eq!(json.get("pages").and_then(|v| v.as_i64()), Some(12));
    assert!(json.get("text").and_then(|v| v.as_str()).is_some_and(|t| t.ends_with("[… cut]")));
    assert!(DocumentView::new("files", "a.xlsx", "/x/a.xlsx", Place::Unknown).json().get("page").is_none());
    let slide = DocumentView::new("files", "d.pptx", "/x/d.pptx", Place::page_with_unit(7, 20, "Roadmap", "slide")).json();
    assert_eq!(slide.get("unit").and_then(|v| v.as_str()), Some("slide"));
    assert_eq!(slide.get("page").and_then(|v| v.as_i64()), Some(7));
    assert!(DocumentView::PAGED.contains(&"pptx") && !DocumentView::PAGED.contains(&"xlsx"));
}

#[test]
fn a_selected_conversation_goes_with_its_keys() {
    let json = MailSelection::new(
        "conversation",
        vec![
            MailSelectionMessage::new("Bank/X", "a1", "Delivery", "Anna", Some("2026-11-02T09:15:00Z".into())),
            MailSelectionMessage::new("Bank/X", "a2", "RE: Delivery", "Me", None),
        ],
    )
    .json();
    assert_eq!(json.get("kind").and_then(|v| v.as_str()), Some("conversation"));
    let messages = json.get("messages").and_then(|v| v.as_array()).cloned().unwrap_or_default();
    assert_eq!(messages.iter().map(|m| m.get("key").and_then(|k| k.as_str())).collect::<Vec<_>>(), [Some("a1"), Some("a2")]);
    assert!(messages[1].get("sent").is_none());
}

// Edge cases. Every expected value below is what the Swift code gives (run on macOS).

#[test]
fn parts_and_cuts_keep_whole_characters_as_in_swift() {
    let combining = "e\u{301}".repeat(7000);
    let cut = DocumentView::cut(&combining);
    assert_eq!((cut.chars().count(), cut.ends_with("[… cut]")), (12_008, true));
    assert_eq!(DocumentView::part("ab\r\ncd\r\nef", 0.5, 0.5), "cd\r\n");
    let part = DocumentView::part(&"👍🏽".repeat(5000), 0.5, 0.5);
    assert_eq!((part.chars().count(), part.ends_with("[… cut]")), (3000, false));
    assert_eq!(DocumentView::part("abc", 2.0, -1.0), "abc");
    assert_eq!(DocumentView::part("abc\ndef", 0.9, 0.1), "abc\ndef");
    let part = DocumentView::part(&"e\u{301}".repeat(5000), 0.5, 0.5);
    assert_eq!((part.len(), part.chars().next()), (12_000, Some('e')));
}

#[test]
fn a_part_goes_to_the_assistant_in_whole_percents() {
    let json = DocumentView::new("files", "a.txt", "/a", Place::Part { from: 0.425, to: 0.0049, text: "x".into() }).json();
    // JSONSerialization wrote {"file":"\/a","from":43,"name":"a.txt","tab":"files","text":"x","to":0}.
    assert_eq!(serde_json::Value::Object(json).to_string(), r#"{"tab":"files","name":"a.txt","file":"/a","from":43,"to":0,"text":"x"}"#);
}
