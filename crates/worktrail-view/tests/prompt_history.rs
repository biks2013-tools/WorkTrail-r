//! Carried from app/Tests/WorktreeKitTests/WorktreeKitTests.swift (`PromptHistoryTests`), with tests of our own.

use worktrail_view::prompt_history::PromptHistory;

fn strings(items: &[&str]) -> Vec<String> {
    items.iter().map(|s| s.to_string()).collect()
}

#[test]
fn walks_back_and_forth_and_returns_to_the_unsent_text() {
    let mut history = PromptHistory::default();
    history.add("first");
    history.add("second");
    history.add("second");
    assert_eq!(history.entries(), strings(&["first", "second"]));
    assert_eq!(history.next(), None);
    assert_eq!(history.previous("half written").as_deref(), Some("second"));
    assert_eq!(history.previous("second").as_deref(), Some("first"));
    assert_eq!(history.previous("first"), None);
    assert_eq!(history.next().as_deref(), Some("second"));
    assert_eq!(history.next().as_deref(), Some("half written"));
    assert_eq!(history.next(), None);
}

#[test]
fn keeps_only_the_newest_and_stops_walking_on_send() {
    let mut history = PromptHistory::new(strings(&["a", "b", "c"]), 2);
    assert_eq!(history.entries(), strings(&["b", "c"]));
    assert_eq!(history.previous("").as_deref(), Some("c"));
    history.add("d");
    assert_eq!(history.entries(), strings(&["c", "d"]));
    assert_eq!(history.position(), None);
    let mut empty = PromptHistory::default();
    assert_eq!(empty.previous("x"), None);
}

// Tests of our own.

#[test]
fn a_sent_prompt_is_trimmed_and_an_empty_one_only_stops_the_walk() {
    let mut history = PromptHistory::default();
    assert_eq!(history.limit(), 200);
    history.add("  hello \n");
    history.add("hello");
    assert_eq!(history.entries(), strings(&["hello"]));
    assert_eq!(history.previous("draft").as_deref(), Some("hello"));
    history.add(" \n\u{200B}\u{3000}");
    assert_eq!(history.entries(), strings(&["hello"]));
    assert_eq!(history.position(), None);
    // The unsent text was let go with the send.
    assert_eq!(history.previous("").as_deref(), Some("hello"));
    assert_eq!(history.next().as_deref(), Some(""));
    let mut long = PromptHistory::new(Vec::new(), 200);
    for i in 0..250 {
        long.add(&i.to_string());
    }
    assert_eq!(long.entries().len(), 200);
    assert_eq!(long.entries()[0], "50");
}
