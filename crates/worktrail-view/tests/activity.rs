//! Carried from app/Tests/WorktreeKitTests/WorktreeKitTests.swift (the tests of `Activity.swift`), and the
//! port's own tests of every activity kind and of the copied log.

use jiff::Timestamp;
use jiff::tz::TimeZone;
use serde_json::{Value, json};
use worktrail_view::activity::{ActivityEntry, ActivityKind, Fresh};
use worktrail_view::assistant::AssistantEvent;

fn fresh(id: u64) -> Fresh {
    Fresh {
        id,
        now: Timestamp::from_second(1_000_000).unwrap(),
    }
}

fn activity(line: &str, id: u64) -> ActivityEntry {
    match AssistantEvent::parse(line, fresh(id)) {
        Some(AssistantEvent::Activity(entry)) => entry,
        other => panic!("not an activity: {other:?}"),
    }
}

fn parse(value: Value) -> ActivityEntry {
    ActivityEntry::parse(value.as_object().unwrap(), fresh(9))
}

#[test]
fn reads_the_agents_activity_events() {
    let entry = activity(
        r#"{"type":"activity","at":"2026-11-22T14:40:01.250Z","kind":"tool_start","id":"t-1","name":"read_email","args":{"node":"@abc","email":"3"}}"#,
        1,
    );
    assert_eq!(entry.kind, ActivityKind::ToolStart);
    assert_eq!(entry.title, "read_email");
    assert!(entry.detail.contains("\"email\" : \"3\""));
    assert_eq!(entry.call_id.as_deref(), Some("t-1"));

    let cli = activity(
        r#"{"type":"activity","kind":"cli","args":["email","show","Bank/My Case","3"],"ms":42,"ok":true,"bytes":900}"#,
        2,
    );
    assert_eq!(cli.title, r#"worktree email show "Bank/My Case" 3"#);
    assert_eq!(cli.ms, Some(42));
    assert_eq!(cli.ok, Some(true));

    let failed = activity(
        r#"{"type":"activity","kind":"tool_end","id":"t-1","name":"read_email","ms":5,"ok":false,"error":"no such email"}"#,
        3,
    );
    assert_eq!(failed.detail, "no such email");
    assert!(ActivityEntry::text(&[cli, failed], &TimeZone::UTC).contains("FAILED"));
}

/// The agent's `usage` entry (P-205): the tokens a request sent and received, in the Activity log.
#[test]
fn the_tokens_of_a_request_are_an_entry_of_the_activity_log() {
    let entry = parse(
        json!({"type": "activity", "at": "2026-12-09T19:38:43.522Z", "kind": "usage", "sent": 54468, "received": 36, "cacheRead": 36259, "cacheWrite": 0, "cost": 0.0123}),
    );
    assert_eq!(entry.kind, ActivityKind::Usage);
    assert_eq!(entry.title, "Tokens: 54,468 sent, 36 received");
    assert!(
        entry
            .detail
            .contains("36,259 were read from the model's cache")
    );
    assert!(!entry.detail.contains("written"));
    assert!(entry.detail.contains("$0.0123"));
    // A service that reports no count is said, not shown as zero.
    assert_eq!(
        parse(json!({"kind": "usage", "sent": 0, "received": 0})).title,
        "Tokens: the model's service gave no count"
    );
}

// MARK: the port's own

#[test]
fn every_kind_of_step_has_its_title() {
    let at: Timestamp = "2026-11-22T14:40:01.250Z".parse().unwrap();
    let end = parse(
        json!({"at": "2026-11-22T14:40:01.250Z", "kind": "tool_end", "id": "t-1", "name": "tree", "ms": 7, "ok": true, "chars": 3, "output": "abc", "error": "x"}),
    );
    assert_eq!(
        (
            end.kind,
            end.title.as_str(),
            end.detail.as_str(),
            end.ok,
            end.ms,
            end.call_id.as_deref(),
            end.at
        ),
        (
            ActivityKind::ToolEnd,
            "tree",
            "abc",
            Some(true),
            Some(7),
            Some("t-1"),
            at
        )
    );

    let failed_cli = parse(
        json!({"kind": "cli", "args": ["email", "show", "", "it's", "say \"hi\""], "ms": 9, "ok": false, "bytes": 0, "error": "no such node"}),
    );
    assert_eq!(
        failed_cli.title,
        r#"worktree email show "" "it's" "say \"hi\"""#
    );
    assert_eq!(failed_cli.detail, "no such node");
    assert_eq!(failed_cli.ok, Some(false));
    // Without `ok` the bytes are said.
    assert_eq!(
        parse(json!({"kind": "cli", "args": ["tree"], "bytes": 12})).detail,
        "12 bytes of output"
    );
    // Arguments that are not all text are none.
    assert_eq!(
        parse(json!({"kind": "cli", "args": ["tree", 3]})).title,
        "worktree "
    );

    let asked = parse(json!({"kind": "approval_asked", "summary": "Rename X"}));
    assert_eq!(
        (asked.kind, asked.title.as_str(), asked.ok),
        (ActivityKind::ApprovalAsked, "Asks your yes: Rename X", None)
    );
    let allowed =
        parse(json!({"kind": "approval", "summary": "Rename X", "answer": "allowed (allow all)"}));
    assert_eq!(
        (allowed.kind, allowed.title.as_str(), allowed.ok),
        (
            ActivityKind::Approval,
            "Rename X — allowed (allow all)",
            Some(true)
        )
    );
    assert_eq!(
        parse(json!({"kind": "approval", "summary": "Rename X", "answer": "deny"})).ok,
        Some(false)
    );
    let refused = parse(json!({"kind": "refused", "summary": "Rename X"}));
    assert_eq!(
        (refused.kind, refused.title.as_str(), refused.ok),
        (
            ActivityKind::Refused,
            "Not made (nobody to approve): Rename X",
            Some(false)
        )
    );
    let extract = parse(json!({"kind": "extract", "path": "/a/b.pdf"}));
    assert_eq!(
        (extract.kind, extract.title.as_str()),
        (ActivityKind::Extract, "The app reads /a/b.pdf")
    );

    // A kind the app does not know keeps all of the line, as pretty JSON with sorted keys.
    let other = parse(json!({"type": "activity", "kind": "new_kind", "key": "tree", "n": 1}));
    assert_eq!(other.kind, ActivityKind::Other);
    assert_eq!(other.title, "new_kind");
    assert_eq!(
        other.detail,
        "{\n  \"key\" : \"tree\",\n  \"kind\" : \"new_kind\",\n  \"n\" : 1,\n  \"type\" : \"activity\"\n}"
    );
    // Arguments that are not an object or a list give no detail.
    assert_eq!(
        parse(json!({"kind": "tool_start", "name": "x", "args": "text"})).detail,
        ""
    );
    assert_eq!(
        parse(json!({"kind": "tool_start", "name": "x"}))
            .call_id
            .as_deref(),
        Some("")
    );
}

#[test]
fn the_time_is_the_agents_with_fractions_or_now() {
    let now = Timestamp::from_second(1_000_000).unwrap();
    assert_eq!(parse(json!({"kind": "extract", "path": "/a"})).at, now);
    // The Swift's formatter takes only a time with fractions of a second.
    assert_eq!(
        parse(json!({"kind": "extract", "at": "2026-11-22T14:40:01Z"})).at,
        now
    );
    assert_eq!(
        parse(json!({"kind": "extract", "at": "2026-11-22T14:40:01.5Z"})).at,
        "2026-11-22T14:40:01.5Z".parse::<Timestamp>().unwrap()
    );
}

#[test]
fn usage_counts_cache_and_cost() {
    let entry = parse(
        json!({"kind": "usage", "sent": 1234567, "received": 1000, "cacheRead": 0, "cacheWrite": 2048, "cost": 0.00005}),
    );
    assert_eq!(entry.title, "Tokens: 1,234,567 sent, 1,000 received");
    assert_eq!(
        entry.detail,
        "1,234,567 tokens sent to the model\n1,000 tokens received from it\nof those sent, 2,048 were written to the model's cache\ncost at the catalog's price: $0.0001"
    );
    assert_eq!(
        parse(json!({"kind": "usage", "sent": 0, "received": 3, "cost": 0})).detail,
        "0 tokens sent to the model\n3 tokens received from it"
    );
    assert_eq!(
        parse(json!({"kind": "usage"})).title,
        "Tokens: the model's service gave no count"
    );
    // As in the Swift, a negative count is grouped with its sign as a digit.
    assert_eq!(
        parse(json!({"kind": "usage", "sent": 5, "received": -123456})).title,
        "Tokens: 5 sent, -,123,456 received"
    );
}

#[test]
fn entries_are_the_same_when_their_ids_are() {
    let line = r#"{"type":"activity","kind":"extract","path":"/a"}"#;
    assert_ne!(activity(line, 1), activity(line, 2));
    assert_eq!(
        activity(line, 1),
        ActivityEntry::new(fresh(1), ActivityKind::Question, "other")
    );
}

#[test]
fn the_log_is_copied_as_text() {
    let mut question = ActivityEntry::new(
        Fresh {
            id: 1,
            now: "2026-11-22T14:40:01.250Z".parse().unwrap(),
        },
        ActivityKind::Question,
        "When?",
    );
    question.task = Some("tree".into());
    let mut ended = ActivityEntry::new(
        Fresh {
            id: 2,
            now: "2026-11-22T14:41:02Z".parse().unwrap(),
        },
        ActivityKind::RunEnd,
        "The answer stopped: aborted",
    );
    ended.ok = Some(false);
    ended.ms = Some(61_000);
    ended.detail = "first\n\nlast".into();
    let athens = TimeZone::fixed(jiff::tz::offset(2));
    assert_eq!(
        ActivityEntry::text(&[question, ended], &athens),
        "16:40:01  question  When?\n16:41:02  runEnd  The answer stopped: aborted  (61000 ms)  FAILED\n    first\n    \n    last"
    );
    assert_eq!(ActivityEntry::text(&[], &TimeZone::UTC), "");
}

/// Swift cuts the detail at "\n" characters: "\r\n" is one character there, so it is not a cut.
#[test]
fn the_detail_is_cut_only_at_whole_line_feeds() {
    let mut entry = ActivityEntry::new(fresh(1), ActivityKind::ToolEnd, "read_email");
    entry.detail = "a\r\nb\nc".into();
    assert_eq!(
        ActivityEntry::text(&[entry], &TimeZone::UTC),
        "13:46:40  toolEnd  read_email\n    a\r\nb\n    c"
    );
}
