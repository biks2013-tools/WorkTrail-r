//! Carried from app/Tests/WorktreeKitTests/WorktreeKitTests.swift (the tests of `Assistant.swift`), and the
//! port's own tests of every event kind, broken lines, the requests and the pure parts of the process.

use std::collections::BTreeMap;
use std::sync::Mutex;

use jiff::Timestamp;
use serde_json::{Value, json};
use worktrail_view::activity::{ActivityKind, Fresh};
use worktrail_view::assistant::process::{
    self, CATALOG_FAILURE, frame, once_answer, serve_arguments, test_arguments,
};
use worktrail_view::assistant::*;

fn fresh() -> Fresh {
    Fresh {
        id: 1,
        now: Timestamp::from_second(1_000_000).unwrap(),
    }
}

fn event(line: &str) -> Option<AssistantEvent> {
    AssistantEvent::parse(line, fresh())
}

fn line(text: &str) -> Option<AssistantLine> {
    AssistantLine::parse(text, fresh())
}

fn map(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
    pairs
        .iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect()
}

fn opened(key: &str, history: Vec<HistoryItem>) -> AssistantEvent {
    AssistantEvent::Opened {
        key: key.into(),
        history,
    }
}

fn text(delta: &str, reset: bool) -> AssistantEvent {
    AssistantEvent::Text {
        delta: delta.into(),
        reset,
    }
}

fn run_end(failure: Option<&str>, answer: Option<&str>) -> AssistantEvent {
    AssistantEvent::RunEnd {
        failure: failure.map(Into::into),
        answer: answer.map(Into::into),
    }
}

fn confirm(id: &str, summary: &str, once: bool, web: bool) -> AssistantEvent {
    AssistantEvent::Confirm {
        id: id.into(),
        summary: summary.into(),
        once,
        web,
    }
}

// MARK: carried

#[test]
fn the_assistants_catalog_says_what_each_provider_needs() {
    let json = r##"{"providers":[{"id":"azure","name":"Azure OpenAI","group":"standard","configured":true,"note":"n","fields":[{"key":"AZURE_OPENAI_API_KEY","label":"API key","secret":true,"required":true},{"key":"AZURE_OPENAI_ENDPOINT","label":"Endpoint","secret":false,"required":true,"hint":"https://<resource>.openai.azure.com"}],"models":[{"id":"gpt-5","name":"GPT-5"}]},{"id":"ollama","name":"Ollama","group":"standard","configured":true,"problem":"Ollama does not answer","fields":[],"models":[]}]}"##;
    let catalog: AssistantCatalog = serde_json::from_str(json).unwrap();
    assert_eq!(
        catalog
            .providers
            .iter()
            .map(|p| p.id.as_str())
            .collect::<Vec<_>>(),
        ["azure", "ollama"]
    );
    assert_eq!(
        catalog.providers[0]
            .fields
            .iter()
            .map(|f| f.key.as_str())
            .collect::<Vec<_>>(),
        ["AZURE_OPENAI_API_KEY", "AZURE_OPENAI_ENDPOINT"]
    );
    assert!(
        catalog.providers[0].fields[0].secret
            && catalog.providers[0].fields[1].hint.as_deref()
                == Some("https://<resource>.openai.azure.com")
    );
    assert!(
        catalog.providers[1].problem.as_deref() == Some("Ollama does not answer")
            && catalog.providers[1].note.is_none()
    );
    let test: ModelTest =
        serde_json::from_str(r##"{"ok":true,"message":"The model answered: ready","ms":412}"##)
            .unwrap();
    assert_eq!(test, ModelTest::new(true, "The model answered: ready", 412));
}

#[test]
fn parses_the_agents_events() {
    assert_eq!(
        event(r#"{"type":"ready","provider":"deepseek","model":"deepseek-flash"}"#),
        Some(AssistantEvent::Ready {
            provider: "deepseek".into(),
            model: "deepseek-flash".into()
        })
    );
    assert_eq!(
        event(
            r#"{"type":"opened","key":"node:a","focus":null,"history":[{"role":"user","text":"γεια"},{"role":"assistant","text":"hello"}]}"#
        ),
        Some(opened(
            "node:a",
            vec![
                HistoryItem::new(true, "γεια"),
                HistoryItem::new(false, "hello")
            ]
        ))
    );
    assert_eq!(
        event(r#"{"type":"text","delta":"ab"}"#),
        Some(text("ab", false))
    );
    assert_eq!(
        event(r#"{"type":"window","key":"tree","node":"k3f9x2ab"}"#),
        Some(AssistantEvent::Window {
            node: "k3f9x2ab".into()
        })
    );
    assert_eq!(
        event(r#"{"type":"text","delta":"ab","reset":true}"#),
        Some(text("ab", true))
    );
    assert_eq!(
        event(r#"{"type":"run_end","answer":"done"}"#),
        Some(run_end(None, Some("done")))
    );
    assert_eq!(
        event(r#"{"type":"run_end","failure":"aborted"}"#),
        Some(run_end(Some("aborted"), None))
    );
    assert_eq!(
        event(r#"{"type":"confirm","id":"a1","summary":"Move X"}"#),
        Some(confirm("a1", "Move X", false, false))
    );
    assert_eq!(
        event(
            r#"{"type":"confirm","id":"a3","summary":"Search the web for: \"rates\"","web":true}"#
        ),
        Some(confirm("a3", "Search the web for: \"rates\"", false, true))
    );
    assert_eq!(
        event(r#"{"type":"confirm","id":"a2","summary":"Send this email","once":true}"#),
        Some(confirm("a2", "Send this email", true, false))
    );
    assert_eq!(
        event(r#"{"type":"extract","id":"x1","path":"/a.pdf"}"#),
        Some(AssistantEvent::Extract {
            id: "x1".into(),
            path: "/a.pdf".into()
        })
    );
    assert_eq!(
        event(r#"{"type":"changed"}"#),
        Some(AssistantEvent::Changed)
    );
    assert_eq!(event("not json"), None);
    assert_eq!(event(r#"{"type":"something-new"}"#), None);
    // Several conversations are written at the same time: every line of one says which.
    assert_eq!(
        line(r#"{"type":"text","key":"node:a","delta":"ab"}"#),
        Some(AssistantLine {
            key: Some("node:a".into()),
            node_path: None,
            event: text("ab", false)
        })
    );
    assert_eq!(
        line(r#"{"type":"run_end","key":"tree","answer":"done"}"#),
        Some(AssistantLine {
            key: Some("tree".into()),
            node_path: None,
            event: run_end(None, Some("done"))
        })
    );
    assert_eq!(
        line(r#"{"type":"changed"}"#),
        Some(AssistantLine {
            key: None,
            node_path: None,
            event: AssistantEvent::Changed
        })
    );
    assert_eq!(
        line(r#"{"type":"opened","key":"node:a","focus":{"id":"a","path":"Bank/X"},"history":[]}"#),
        Some(AssistantLine {
            key: Some("node:a".into()),
            node_path: Some("Bank/X".into()),
            event: opened("node:a", vec![])
        })
    );
    // A conversation that was attached is only shown again: the app keeps what it has.
    assert_eq!(
        line(r#"{"type":"opened","key":"node:a","focus":{"id":"a","path":"Bank/X"},"live":true,"running":true}"#).map(|l| l.event),
        Some(AssistantEvent::Shown { key: "node:a".into(), running: true })
    );
    assert_eq!(
        line(r#"{"type":"transferred","from":"tree","to":"node:ab","focus":{"id":"ab","path":"Bank/X"}}"#).and_then(|l| l.key),
        Some("tree".to_string())
    );
    assert_eq!(line("not json"), None);
    // What counts as a sign that a task is going on: its own steps, not the app's answers and not lines of no task.
    let alive = |text: &str| line(text).map(|l| l.is_sign_of_life());
    assert_eq!(
        alive(r#"{"type":"text","key":"node:a","delta":"ab"}"#),
        Some(true)
    );
    assert_eq!(
        alive(r#"{"type":"tool","key":"node:a","name":"read_email"}"#),
        Some(true)
    );
    assert_eq!(
        alive(
            r#"{"type":"activity","key":"node:a","kind":"cli","args":["tree"],"ms":4,"ok":true}"#
        ),
        Some(true)
    );
    assert_eq!(
        alive(r#"{"type":"progress","key":"tree","text":"Page 3 of 9"}"#),
        Some(true)
    );
    assert_eq!(
        alive(r#"{"type":"confirm","key":"tree","id":"a1","summary":"Move X"}"#),
        Some(true)
    );
    assert_eq!(
        alive(r#"{"type":"opened","key":"node:a","focus":null,"live":true,"running":true}"#),
        Some(false)
    );
    assert_eq!(
        alive(r#"{"type":"past","key":"node:a","items":[]}"#),
        Some(false)
    );
    assert_eq!(
        alive(r#"{"type":"error","key":"node:a","message":"no"}"#),
        Some(false)
    );
    assert_eq!(alive(r#"{"type":"changed"}"#), Some(false));
    assert_eq!(alive(r#"{"type":"text","delta":"ab"}"#), Some(false));
}

#[test]
fn a_task_is_possibly_stuck_after_two_minutes_of_silence_unless_it_waits_for_the_user() {
    let start = Timestamp::from_second(1_000_000).unwrap();
    let after = |seconds: i64| Timestamp::from_second(1_000_000 + seconds).unwrap();
    assert_eq!(
        TaskHealth::of(start, false, after(119)),
        TaskHealth::Working
    );
    assert_eq!(
        TaskHealth::of(start, false, after(120)),
        TaskHealth::Quiet { seconds: 120 }
    );
    assert_eq!(
        TaskHealth::of(start, false, after(400)),
        TaskHealth::Quiet { seconds: 400 }
    );
    // Waiting for the user's yes is silence that is expected, however long.
    assert_eq!(
        TaskHealth::of(start, true, after(4000)),
        TaskHealth::Waiting
    );
    assert_eq!(TaskHealth::span(40), "40 s");
    assert_eq!(TaskHealth::span(185), "3 min");
    assert_eq!(TaskHealth::span(3900), "1 h 05 min");
}

/// The Swift test writes the tool's `.env` under a temporary home and lets `AssistantSettings.load` read it;
/// here the file's values are given as a map. Its second half (`save` writing the file, the text after two
/// saves, the file's mode 0600) belongs to `AppConfig.save` and is not carried; what `save` gives it is checked
/// (`save_pairs`), and the choice read back after it.
#[test]
fn the_assistant_needs_its_path_and_gets_the_keys_of_the_env_file() {
    let prefix = "WORKTREE_";
    let home = "/tmp/home";
    let env_file = format!("{home}/.tool-agents/worktree/.env");
    let exists = |path: &str| std::path::Path::new(path).exists();
    let load = |shell: &BTreeMap<String, String>, file: &BTreeMap<String, String>| {
        AssistantSettings::load(prefix, "/bin/ls", shell, file, &env_file, exists)
    };
    let error = load(&map(&[]), &map(&[("A", "1")])).unwrap_err();
    assert!(error.message.contains("WORKTREE_APP_AGENT"));
    assert!(
        load(
            &map(&[]),
            &map(&[("WORKTREE_APP_AGENT", "/no/such/main.js")])
        )
        .is_err()
    );

    let mut configured = map(&[
        ("WORKTREE_APP_AGENT", "/bin/cat"),
        ("DEEPSEEK_API_KEY", "k"),
    ]);
    let settings = load(&map(&[("PATH", "/usr/bin")]), &configured).unwrap();
    assert_eq!(settings.agent, "/bin/cat");
    assert_eq!(settings.choice(), None);
    assert_eq!(
        settings
            .environment
            .get("DEEPSEEK_API_KEY")
            .map(String::as_str),
        Some("k")
    );
    assert_eq!(
        settings
            .environment
            .get("WORKTREE_AGENT_CLI")
            .map(String::as_str),
        Some("/bin/ls")
    );
    assert_eq!(
        settings.environment.get("WORKTREE_AGENT_HOME").cloned(),
        Some(format!("{home}/.tool-agents/worktree/agent"))
    );

    for choice in [
        AssistantChoice::new("openai", "gpt-x"),
        AssistantChoice::new("deepseek", "deepseek-flash"),
    ] {
        configured.extend(AssistantSettings::save_pairs(prefix, &choice));
    }
    assert_eq!(
        AssistantSettings::save_pairs(prefix, &AssistantChoice::new("deepseek", "deepseek-flash")),
        vec![
            (
                "WORKTREE_AGENT_LLM_PROVIDER".to_string(),
                "deepseek".to_string()
            ),
            (
                "WORKTREE_AGENT_LLM_MODEL".to_string(),
                "deepseek-flash".to_string()
            )
        ]
    );
    assert_eq!(
        load(&map(&[]), &configured).unwrap().choice(),
        Some(AssistantChoice::new("deepseek", "deepseek-flash"))
    );
}

struct FakeReader;

impl DocumentReader for FakeReader {
    fn pdf(&self, path: &str) -> PdfOpening {
        if std::path::Path::new(path).exists() {
            PdfOpening::Pages(vec![])
        } else {
            PdfOpening::CannotOpen
        }
    }
    fn rich_text(&self, path: &str) -> Result<String, String> {
        Ok(format!("rich text of {path}"))
    }
}

/// The Swift test also reads a real RTF file (`== "Hello world."`): that part needs AppKit's reader and is the
/// ignored test below. What is carried: the two refusals.
#[test]
fn reads_rich_text_for_the_agent_and_refuses_what_it_cannot_read() {
    let folder = "/no/such/folder";
    assert!(matches!(
        extract(&format!("{folder}/a.zip"), &FakeReader),
        Err(ExtractError::Refused(_))
    ));
    assert!(matches!(
        extract(&format!("{folder}/missing.pdf"), &FakeReader),
        Err(ExtractError::Refused(_))
    ));
}

#[test]
#[ignore = "needs a real rich text reader (AppKit's NSAttributedString in the Swift); the port takes the reader as a trait"]
fn reads_rich_text_for_the_agent_with_a_real_reader() {
    // Swift: `{\rtf1\ansi Hello \b world\b0 .}` written to a.rtf reads as "Hello world.".
    panic!("no rich text reader in this crate");
}

/// The port's own: rich text goes to the reader's `rich_text`, and what it gives is the answer.
#[test]
fn rich_text_goes_to_the_rich_text_reader() {
    let folder = "/no/such/folder";
    assert_eq!(
        extract(&format!("{folder}/a.rtf"), &FakeReader),
        Ok(format!("rich text of {folder}/a.rtf"))
    );
    assert_eq!(
        extract(&format!("{folder}/a.DOC"), &FakeReader),
        Ok(format!("rich text of {folder}/a.DOC"))
    );
}

#[test]
fn reads_the_history_of_a_node() {
    let event = event(
        r#"{"type":"past","key":"node:x","items":[{"id":7,"title":"Πότε παραδίδει;","questions":3,"started":"2026-11-22T17:00:01.500Z","ended":"2026-11-22T18:00:00.000Z"},{"id":4,"title":"Old","questions":1,"started":null,"ended":"2026-11-20T10:00:00.000Z"}]}"#,
    );
    let Some(AssistantEvent::Past(items)) = event else {
        panic!("not past")
    };
    assert_eq!(items.iter().map(|i| i.id).collect::<Vec<_>>(), [7, 4]);
    assert_eq!(items[0].title, "Πότε παραδίδει;");
    assert_eq!(items[0].questions, 3);
    assert!(items[0].started.is_some());
    assert!(items[1].started.is_none());
}

#[test]
fn reads_where_the_conversation_went() {
    assert_eq!(
        event(
            r#"{"type":"transferred","from":"tree","to":"node:ab","focus":{"id":"ab","path":"Bank/X"}}"#
        ),
        Some(AssistantEvent::Transferred {
            to: Some("ab".into())
        })
    );
    assert_eq!(
        event(r#"{"type":"transferred","from":"node:ab","to":"tree","focus":null}"#),
        Some(AssistantEvent::Transferred { to: None })
    );
}

#[test]
fn history_items_carry_their_time_and_the_status_then() {
    let event = event(
        r#"{"type":"opened","key":"node:x","history":[{"role":"user","text":"Q","at":"2026-11-23T18:33:08.123Z","status":"active"},{"role":"assistant","text":"A","at":"2026-11-23T18:33:20.000Z"},{"role":"user","text":"Old"}]}"#,
    );
    let Some(AssistantEvent::Opened { history, .. }) = event else {
        panic!("not opened")
    };
    assert!(history[0].at.is_some());
    assert_eq!(history[0].status.as_deref(), Some("active"));
    assert!(history[1].at.is_some());
    assert_eq!(history[1].status, None);
    assert!(history[2].at.is_none());
}

// MARK: the port's own: every event kind

#[test]
fn every_event_kind_of_the_agent_has_its_case() {
    assert_eq!(
        event(r#"{"type":"run_start","key":"tree"}"#),
        Some(AssistantEvent::RunStart)
    );
    assert_eq!(
        event(r#"{"type":"tool","key":"tree","name":"read_email"}"#),
        Some(AssistantEvent::Tool {
            name: "read_email".into()
        })
    );
    assert_eq!(
        event(r#"{"type":"progress","key":"tree","text":"Page 3 of 9"}"#),
        Some(AssistantEvent::Progress {
            text: "Page 3 of 9".into()
        })
    );
    assert_eq!(
        event(r#"{"type":"run_end","key":"tree"}"#),
        Some(run_end(None, None))
    );
    assert_eq!(
        event(r#"{"type":"error","key":"tree","message":"no"}"#),
        Some(AssistantEvent::Error("no".into()))
    );
    assert_eq!(
        event(r#"{"type":"error"}"#),
        Some(AssistantEvent::Error(String::new()))
    );
    assert_eq!(
        event(r#"{"type":"fatal","message":"WORKTREE_AGENT_HOME is not set"}"#),
        Some(AssistantEvent::Fatal(
            "WORKTREE_AGENT_HOME is not set".into()
        ))
    );
    assert_eq!(
        event(r#"{"type":"past","key":"node:a","items":[]}"#),
        Some(AssistantEvent::Past(vec![]))
    );
    let Some(AssistantEvent::Activity(entry)) =
        event(r#"{"type":"activity","kind":"approval_asked","summary":"Move X"}"#)
    else {
        panic!("not an activity")
    };
    assert_eq!(entry.kind, ActivityKind::ApprovalAsked);
    assert_eq!(entry.title, "Asks your yes: Move X");
    // `refused` is printed by the agent only when no app is there (`assistant ask`); the app has no case for it.
    assert_eq!(
        event(r#"{"type":"refused","key":"tree","summary":"Move X"}"#),
        None
    );
    // Missing fields are empty, as `string(_:)` gives them.
    assert_eq!(
        event(r#"{"type":"ready"}"#),
        Some(AssistantEvent::Ready {
            provider: String::new(),
            model: String::new()
        })
    );
    assert_eq!(
        event(r#"{"type":"window"}"#),
        Some(AssistantEvent::Window {
            node: String::new()
        })
    );
    assert_eq!(event(r#"{"type":"opened"}"#), Some(opened("", vec![])));
}

#[test]
fn broken_lines_give_nothing_or_what_foundation_reads() {
    assert_eq!(event(""), None);
    assert_eq!(event("[1,2]"), None);
    assert_eq!(event(r#""text""#), None);
    assert_eq!(event(r#"{"kind":"text"}"#), None);
    assert_eq!(event(r#"{"type":3}"#), None);
    assert_eq!(event(r#"{"type":"text","delta":"ab""#), None);
    assert_eq!(line(r#"{"type":"nope","key":"tree"}"#), None);
    // A field of the wrong type is read as missing.
    assert_eq!(
        event(r#"{"type":"text","delta":5,"reset":"yes"}"#),
        Some(text("", false))
    );
    assert_eq!(
        event(r#"{"type":"run_end","failure":1}"#),
        Some(run_end(None, None))
    );
    // A number 1 is a `true` for `as? Bool`, 2 is not.
    assert_eq!(
        event(r#"{"type":"text","delta":"a","reset":1}"#),
        Some(text("a", true))
    );
    assert_eq!(
        event(r#"{"type":"text","delta":"a","reset":2}"#),
        Some(text("a", false))
    );
    assert_eq!(
        event(r#"{"type":"opened","key":"k","live":1}"#),
        Some(AssistantEvent::Shown {
            key: "k".into(),
            running: false
        })
    );
    // One item that is not an object empties the whole list (`as? [[String: Any]]`).
    assert_eq!(
        event(r#"{"type":"opened","key":"k","history":[{"role":"user","text":"a"},3]}"#),
        Some(opened("k", vec![]))
    );
    assert_eq!(
        event(r#"{"type":"past","items":[{"id":1},"x"]}"#),
        Some(AssistantEvent::Past(vec![]))
    );
    // An item without a numeric id is left out; the rest stay.
    let Some(AssistantEvent::Past(items)) =
        event(r#"{"type":"past","items":[{"id":"1"},{"id":2,"started":"2026-11-22T17:00:01Z"}]}"#)
    else {
        panic!("not past")
    };
    assert_eq!(items.len(), 1);
    assert_eq!(
        items[0],
        PastConversation {
            id: 2,
            title: String::new(),
            questions: 0,
            started: None,
            ended: None
        }
    );
    // A status that is there but not text is "" (the key is there), not None.
    let Some(AssistantEvent::Opened { history, .. }) = event(
        r#"{"type":"opened","history":[{"role":"user","text":"Q","status":null,"at":"2026-11-23T18:33:08Z"}]}"#,
    ) else {
        panic!("not opened")
    };
    assert_eq!(history[0].status.as_deref(), Some(""));
    // A history time is read with or without fractions.
    assert_eq!(history[0].at, Some("2026-11-23T18:33:08Z".parse().unwrap()));
    // A transfer whose focus has no id goes to the whole tree; a line's key of a transfer is its `from`.
    assert_eq!(
        line(r#"{"type":"transferred","key":"x","to":"tree","focus":{"path":"P"}}"#),
        Some(AssistantLine {
            key: None,
            node_path: Some("P".into()),
            event: AssistantEvent::Transferred { to: None }
        })
    );
}

// MARK: the port's own: the lines the app sends

#[test]
fn every_request_is_one_line_of_json() {
    let cases: Vec<(AssistantRequest, Value)> = vec![
        (
            AssistantRequest::Open {
                focus: Some(Focus {
                    id: "a".into(),
                    path: "Bank/X".into(),
                }),
            },
            json!({"type":"open","focus":{"id":"a","path":"Bank/X"}}),
        ),
        (
            AssistantRequest::Open { focus: None },
            json!({"type":"open","focus":null}),
        ),
        (
            AssistantRequest::Ask {
                key: "node:a".into(),
                id: "U-1".into(),
                text: "Πότε;".into(),
            },
            json!({"type":"ask","key":"node:a","id":"U-1","text":"Πότε;"}),
        ),
        (
            AssistantRequest::Abort { key: "tree".into() },
            json!({"type":"abort","key":"tree"}),
        ),
        (
            AssistantRequest::New { key: "tree".into() },
            json!({"type":"new","key":"tree"}),
        ),
        (
            AssistantRequest::Resume {
                key: "tree".into(),
                id: 7,
            },
            json!({"type":"resume","key":"tree","id":7}),
        ),
        (
            AssistantRequest::Transfer {
                key: "tree".into(),
                to: Some(Focus {
                    id: "b".into(),
                    path: "B".into(),
                }),
            },
            json!({"type":"transfer","key":"tree","to":{"id":"b","path":"B"}}),
        ),
        (
            AssistantRequest::Transfer {
                key: "node:b".into(),
                to: None,
            },
            json!({"type":"transfer","key":"node:b","to":null}),
        ),
        (
            AssistantRequest::Forget {
                key: "tree".into(),
                id: 4,
            },
            json!({"type":"forget","key":"tree","id":4}),
        ),
        (
            AssistantRequest::Confirmed {
                id: "a1".into(),
                answer: ConfirmAnswer::AllowAll,
            },
            json!({"type":"confirmed","id":"a1","answer":"allow_all"}),
        ),
        (
            AssistantRequest::Confirmed {
                id: "a1".into(),
                answer: ConfirmAnswer::Deny,
            },
            json!({"type":"confirmed","id":"a1","answer":"deny"}),
        ),
        (
            AssistantRequest::Past {
                key: "node:a".into(),
            },
            json!({"type":"past","key":"node:a"}),
        ),
        (
            AssistantRequest::Extracted {
                id: "x1".into(),
                result: Ok("[page 1]\nHello".into()),
            },
            json!({"type":"extracted","id":"x1","text":"[page 1]\nHello"}),
        ),
        (
            AssistantRequest::Extracted {
                id: "x1".into(),
                result: Err("the PDF cannot be opened".into()),
            },
            json!({"type":"extracted","id":"x1","error":"the PDF cannot be opened"}),
        ),
        (
            AssistantRequest::View {
                view: Some(json!({"tab":"documents","name":"a.pdf","file":"/a.pdf","page":3})),
            },
            json!({"type":"view","view":{"tab":"documents","name":"a.pdf","file":"/a.pdf","page":3}}),
        ),
        (
            AssistantRequest::View { view: None },
            json!({"type":"view","view":null}),
        ),
        (
            AssistantRequest::Selected { selected: None },
            json!({"type":"selected","selected":null}),
        ),
    ];
    for (request, expected) in cases {
        let line = request.line();
        assert!(
            line.ends_with('\n') && !line[..line.len() - 1].contains('\n'),
            "{line:?}"
        );
        assert_eq!(serde_json::from_str::<Value>(&line).unwrap(), expected);
    }
    assert_eq!(
        frame(&json!({"type":"abort","key":"tree"})),
        "{\"type\":\"abort\",\"key\":\"tree\"}\n"
    );
}

#[derive(Default)]
struct FakeTransport {
    sent: Mutex<Vec<String>>,
    stopped: Mutex<bool>,
}

impl Transport for FakeTransport {
    fn send(&self, line: &str) -> Result<(), String> {
        self.sent.lock().unwrap().push(line.to_string());
        Ok(())
    }
    fn stop(&self) {
        *self.stopped.lock().unwrap() = true;
    }
}

#[test]
fn requests_go_through_the_transport() {
    let transport = FakeTransport::default();
    process::send(&transport, &AssistantRequest::Past { key: "tree".into() }).unwrap();
    process::send(&transport, &AssistantRequest::Abort { key: "tree".into() }).unwrap();
    transport.stop();
    assert_eq!(
        *transport.sent.lock().unwrap(),
        [
            "{\"type\":\"past\",\"key\":\"tree\"}\n",
            "{\"type\":\"abort\",\"key\":\"tree\"}\n"
        ]
    );
    assert!(*transport.stopped.lock().unwrap());
}

// MARK: the port's own: the pure parts of the process

#[test]
fn output_is_cut_into_lines_across_reads() {
    let mut buffer = LineBuffer::new();
    assert!(buffer.lines(b"{\"type\":\"cha").is_empty());
    assert_eq!(
        buffer.lines(b"nged\"}\n{\"type\":\"text\",\"delta\":\"\xce"),
        ["{\"type\":\"changed\"}"]
    );
    assert_eq!(
        buffer.lines(b"\xb3\"}\n\n"),
        ["{\"type\":\"text\",\"delta\":\"γ\"}", ""]
    );
    assert_eq!(buffer.lines(b"bad \xff\n"), ["bad \u{fffd}"]);
}

#[test]
fn the_last_error_is_a_fatal_line_or_the_last_line_of_the_error_output() {
    let mut last = LastError::new();
    assert_eq!(last.remembered(), "");
    last.error_output(b"first\nsecond\n\n");
    assert_eq!(last.remembered(), "second");
    last.error_output(b"\n");
    assert_eq!(last.remembered(), "second");
    last.line(&line(r#"{"type":"fatal","message":"the model is not known"}"#).unwrap());
    assert_eq!(last.remembered(), "the model is not known");
    last.line(&line(r#"{"type":"changed"}"#).unwrap());
    assert_eq!(last.remembered(), "the model is not known");
}

#[test]
fn a_one_off_run_gives_its_answer_or_its_failure() {
    let settings = AssistantSettings::load(
        "WORKTRAIL_",
        "/cli/main.js",
        &map(&[]),
        &map(&[("WORKTRAIL_APP_AGENT", "/agent/main.js")]),
        "/h/.tool-agents/worktrail/.env",
        |_| true,
    )
    .unwrap();
    assert_eq!(
        serve_arguments(&settings, &["--root".into(), "/r".into()]),
        ["/agent/main.js", "serve", "--root", "/r"]
    );
    assert_eq!(
        process::catalog_arguments(&settings),
        ["/agent/main.js", "catalog"]
    );
    assert_eq!(
        test_arguments(&settings, "openai", "gpt-x"),
        ["/agent/main.js", "test", "openai", "gpt-x"]
    );
    let answer: ModelTest = once_answer(br#"{"ok":false,"message":"no key","ms":3}"#, "x").unwrap();
    assert_eq!(answer, ModelTest::new(false, "no key", 3));
    let failed = once_answer::<AssistantCatalog>(
        b"log\n{\"type\":\"fatal\",\"message\":\"OPENAI_API_KEY is not set\"}\n",
        CATALOG_FAILURE,
    );
    assert_eq!(
        failed,
        Err(CliError::new("assistant", "OPENAI_API_KEY is not set"))
    );
    assert_eq!(
        once_answer::<AssistantCatalog>(b"nothing", CATALOG_FAILURE),
        Err(CliError::new("assistant", CATALOG_FAILURE))
    );
}

#[test]
fn the_settings_take_the_prefix_they_are_given() {
    let exists = |path: &str| path == "/agent/main.js";
    let file = map(&[
        ("WORKTRAIL_APP_AGENT", " \t/agent/main.js\t "),
        ("WORKTRAIL_AGENT_LLM_PROVIDER", "anthropic"),
        ("WORKTRAIL_AGENT_LLM_MODEL", "claude-x"),
        ("ANTHROPIC_API_KEY", "k"),
        ("PATH", "/from/file"),
    ]);
    let settings = AssistantSettings::load(
        "WORKTRAIL_",
        "/cli",
        &map(&[("PATH", "/usr/bin"), ("HOME", "/h")]),
        &file,
        "/h/.tool-agents/worktrail/.env",
        exists,
    )
    .unwrap();
    // `.whitespaces` are trimmed from the path; the environment keeps the value as it was.
    assert_eq!(settings.agent, "/agent/main.js");
    assert_eq!(
        settings.environment["WORKTRAIL_APP_AGENT"],
        " \t/agent/main.js\t "
    );
    // The file's values are over the shell's.
    assert_eq!(settings.environment["PATH"], "/from/file");
    assert_eq!(settings.environment["HOME"], "/h");
    assert_eq!(settings.environment["ANTHROPIC_API_KEY"], "k");
    assert_eq!(
        settings.environment["WORKTRAIL_AGENT_HOME"],
        "/h/.tool-agents/worktrail/agent"
    );
    assert_eq!(settings.environment["WORKTRAIL_AGENT_CLI"], "/cli");
    assert_eq!(
        settings.choice(),
        Some(AssistantChoice::new("anthropic", "claude-x"))
    );
    // An empty model is no choice.
    let mut empty = file.clone();
    empty.insert("WORKTRAIL_AGENT_LLM_MODEL".into(), String::new());
    assert_eq!(
        AssistantSettings::load("WORKTRAIL_", "/cli", &map(&[]), &empty, "/e/.env", exists)
            .unwrap()
            .choice(),
        None
    );
    // The messages name the variable and the file.
    let missing = AssistantSettings::load(
        "WORKTRAIL_",
        "/cli",
        &map(&[]),
        &map(&[("WORKTRAIL_APP_AGENT", "  ")]),
        "/e/.env",
        exists,
    )
    .unwrap_err();
    assert_eq!(
        missing.message,
        "WORKTRAIL_APP_AGENT is not set. Set it to the absolute path of the built assistant (agent/dist/src/main.js) in /e/.env."
    );
    let relative = AssistantSettings::load(
        "WORKTRAIL_",
        "/cli",
        &map(&[("WORKTRAIL_APP_AGENT", "agent/main.js")]),
        &map(&[]),
        "/e/.env",
        |_| true,
    )
    .unwrap_err();
    assert_eq!(
        relative.message,
        "WORKTRAIL_APP_AGENT points to agent/main.js, which does not exist. Build the assistant: cd agent && npm install && npm run build."
    );
}

#[test]
fn health_and_spans_at_their_edges() {
    let start = Timestamp::from_second(1_000_000).unwrap();
    let later = Timestamp::from_millisecond(1_000_000_000 + 150_900).unwrap();
    assert_eq!(
        TaskHealth::of(start, false, later),
        TaskHealth::Quiet { seconds: 150 }
    );
    assert_eq!(
        TaskHealth::of_with(
            start,
            false,
            Timestamp::from_second(1_000_010).unwrap(),
            10.0
        ),
        TaskHealth::Quiet { seconds: 10 }
    );
    assert_eq!(TaskHealth::of(start, false, start), TaskHealth::Working);
    assert_eq!(TaskHealth::span(-5), "0 s");
    assert_eq!(TaskHealth::span(59), "59 s");
    assert_eq!(TaskHealth::span(60), "1 min");
    assert_eq!(TaskHealth::span(3600), "1 h 00 min");
    assert_eq!(TaskHealth::span(90_061), "25 h 01 min");
}

struct PdfReader(PdfOpening);

impl DocumentReader for PdfReader {
    fn pdf(&self, _: &str) -> PdfOpening {
        self.0.clone()
    }
    fn rich_text(&self, _: &str) -> Result<String, String> {
        Err("The file couldn’t be opened.".into())
    }
}

#[test]
fn a_pdf_is_read_by_its_pages_and_the_refusals_say_why() {
    let pages = PdfReader(PdfOpening::Pages(vec![
        "One".into(),
        " \n ".into(),
        String::new(),
        "Four".into(),
    ]));
    assert_eq!(
        extract("/a/b.PDF", &pages),
        Ok("[page 1]\nOne\n\n[page 4]\nFour".into())
    );
    assert_eq!(
        extract("/a/b.pdf", &PdfReader(PdfOpening::Pages(vec![]))),
        Ok(String::new())
    );
    let refused = |path: &str, reader: &PdfReader| match extract(path, reader) {
        Err(ExtractError::Refused(error)) => (error.kind, error.message),
        other => panic!("{other:?}"),
    };
    assert_eq!(
        refused("/a.pdf", &PdfReader(PdfOpening::Locked)),
        (
            "extract".into(),
            "the PDF is protected with a password".into()
        )
    );
    assert_eq!(
        refused("/a.pdf", &PdfReader(PdfOpening::CannotOpen)),
        ("extract".into(), "the PDF cannot be opened".into())
    );
    assert_eq!(
        refused("/a/b.ZIP", &pages).1,
        "files of type .ZIP cannot be read"
    );
    assert_eq!(
        refused("/a/.rtf", &pages).1,
        "files of type . cannot be read"
    );
    assert_eq!(
        extract("/a/b.Doc", &pages),
        Err(ExtractError::Reader("The file couldn’t be opened.".into()))
    );
    assert_eq!(path_extension("/a/b.tar.gz"), "gz");
    assert_eq!(path_extension("/a/b."), "");
    assert_eq!(path_extension("/a/b"), "");
}

#[test]
fn the_settings_never_show_their_values_when_printed() {
    let settings = AssistantSettings::load(
        "WORKTRAIL_",
        "/cli",
        &map(&[]),
        &map(&[
            ("WORKTRAIL_APP_AGENT", "/agent/main.js"),
            ("OPENAI_API_KEY", "sk-secret"),
        ]),
        "/e/.env",
        |_| true,
    )
    .unwrap();
    let printed = format!("{settings:?}");
    assert!(printed.contains("OPENAI_API_KEY") && !printed.contains("sk-secret"));
}
