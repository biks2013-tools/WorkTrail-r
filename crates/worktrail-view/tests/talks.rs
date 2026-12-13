//! The assistant as the application sees it (upstream: AssistantModel.swift), against a stand-in for the agent's
//! program: no program is started, the lines are given by hand.

mod common;

use common::{FakeAgent, Hand};
use serde_json::{Value, json};
use std::sync::{Arc, Mutex};
use worktrail_view::assistant::talks::*;
use worktrail_view::assistant::{ConfirmAnswer, TaskHealth};
use worktrail_view::models::TreeItem;

fn node(id: &str, status: Option<&str>) -> TreeItem {
    serde_json::from_value(json!({ "id": id, "path": format!("Bank/{id}"), "kind": "project", "title": id.to_uppercase(), "status": status, "tags": [], "meetings": 0, "emails": 0, "documents": 0, "references": 0, "children": [] })).unwrap()
}

#[derive(Default)]
struct Ears {
    heard: Mutex<Vec<String>>,
}

impl Heard for Ears {
    fn tree_changed(&self) {
        self.heard.lock().unwrap().push("tree".into());
    }
    fn window(&self, node: &str) {
        self.heard.lock().unwrap().push(format!("window {node}"));
    }
    fn transferred(&self, to: Option<&str>) {
        self.heard.lock().unwrap().push(format!("moved {}", to.unwrap_or("tree")));
    }
    fn history(&self, entries: &[String]) {
        self.heard.lock().unwrap().push(format!("history {}", entries.len()));
    }
}

struct Set {
    agent: Arc<FakeAgent>,
    clock: Arc<Hand>,
    ears: Arc<Ears>,
    talks: Talks,
}

fn set() -> Set {
    let (agent, clock, ears) = (Arc::new(FakeAgent::new()), Arc::new(Hand::new()), Arc::new(Ears::default()));
    let talks = Talks::new(agent.clone(), clock.clone(), vec!["an earlier prompt".into()]);
    talks.listen(ears.clone());
    Set { agent, clock, ears, talks }
}

/// Started and ready: generation 1.
fn ready() -> Set {
    let set = set();
    set.talks.start();
    set.talks.line(1, r#"{"type":"ready","provider":"anthropic","model":"claude"}"#);
    set
}

fn line(set: &Set, value: Value) {
    set.talks.line(1, &value.to_string());
}

#[test]
fn it_starts_once_opens_the_node_on_screen_and_needs_a_model_first() {
    let set = set();
    assert_eq!(set.talks.status(), Status::Stopped);
    set.talks.set_focus(Some(&node("n1", None)));
    set.talks.start();
    assert_eq!(set.talks.status(), Status::Starting);
    // Not ready yet: nothing is sent, and a question is not asked.
    set.talks.ask("too early");
    assert!(set.agent.wire().take().is_empty());
    // A second start while it runs starts nothing.
    set.talks.start();
    assert_eq!(set.agent.starts(), 1);
    set.talks.line(1, r#"{"type":"ready","provider":"anthropic","model":"claude"}"#);
    assert_eq!(set.talks.status(), Status::Ready);
    // The conversation is opened, and told what is on screen: nothing yet (upstream sends both after every open).
    assert_eq!(set.agent.wire().take(), vec![json!({ "type": "open", "focus": { "id": "n1", "path": "Bank/n1" } }), json!({ "type": "view", "view": null }), json!({ "type": "selected", "selected": null })]);
    // The same node again asks nothing; the whole tree is opened with no focus.
    set.talks.set_focus(Some(&node("n1", None)));
    assert!(set.agent.wire().take().is_empty());
    set.talks.set_focus(None);
    assert_eq!(set.agent.wire().take()[0], json!({ "type": "open", "focus": null }));

    // No model chosen: the panel shows the model menu and no program is started.
    let bare = self::set();
    *bare.agent.choice.lock().unwrap() = Ok(None);
    bare.talks.start();
    assert_eq!(bare.talks.status(), Status::NeedsModel);
    assert_eq!(bare.agent.starts(), 0);
    assert_eq!(bare.talks.snapshot().catalog_problem.as_deref(), Some("no catalog in a test"));
    // The assistant cannot be set up: the reason is shown.
    let broken = self::set();
    *broken.agent.choice.lock().unwrap() = Err("WORKTRAIL_APP_AGENT is not set.".into());
    broken.talks.start();
    assert_eq!(broken.talks.status(), Status::Failed("WORKTRAIL_APP_AGENT is not set.".into()));
}

#[test]
fn a_question_is_asked_answered_and_logged() {
    let set = ready();
    set.talks.set_focus(Some(&node("n1", Some("active"))));
    set.agent.wire().take();
    set.talks.set_draft("  What is new?\n");
    set.talks.send();
    assert_eq!(set.agent.wire().take(), vec![json!({ "type": "ask", "key": "node:n1", "id": "ask-1", "text": "What is new?" })]);
    let shown = set.talks.snapshot();
    assert_eq!(shown.draft, "");
    assert!(shown.talk.running && shown.talk.activity == "Thinking…");
    assert_eq!(shown.talk.question(), "What is new?");
    assert_eq!(shown.talk.messages[0].status.as_deref(), Some("active"));
    assert_eq!(shown.tasks.len(), 1);
    assert!(set.ears.heard.lock().unwrap().contains(&"history 2".to_string()));

    line(&set, json!({ "type": "run_start", "key": "node:n1" }));
    line(&set, json!({ "type": "tool", "key": "node:n1", "name": "read_email" }));
    assert_eq!(set.talks.snapshot().talk.activity, "Reading an email…");
    line(&set, json!({ "type": "progress", "key": "node:n1", "text": "Slide 3 of 9" }));
    assert_eq!(set.talks.snapshot().talk.activity, "Slide 3 of 9");
    line(&set, json!({ "type": "text", "key": "node:n1", "delta": "Two " }));
    line(&set, json!({ "type": "text", "key": "node:n1", "delta": "emails." }));
    assert_eq!(set.talks.snapshot().talk.streaming, "Two emails.");
    line(&set, json!({ "type": "text", "key": "node:n1", "delta": "Three emails. ", "reset": true }));
    line(&set, json!({ "type": "run_end", "key": "node:n1" }));
    let shown = set.talks.snapshot();
    assert!(!shown.talk.running && shown.talk.streaming.is_empty() && shown.tasks.is_empty());
    assert_eq!(shown.talk.messages.iter().map(|message| (message.role, message.text.as_str())).collect::<Vec<_>>(), [(Role::User, "What is new?"), (Role::Assistant, "Three emails.")]);
    let log = set.talks.activity_log();
    assert_eq!(log.iter().map(|entry| (entry.kind.raw_value(), entry.title.as_str(), entry.task.as_deref())).collect::<Vec<_>>(), [("question", "What is new?", Some("node:n1")), ("runEnd", "Answered", Some("node:n1"))]);
    assert_eq!((log[1].detail.as_str(), log[1].ok), ("Three emails.", Some(true)));

    // An answer that stopped says why; an empty question is not asked; a ready prompt leaves what is typed.
    set.talks.set_draft("being typed");
    set.talks.ask("   ");
    set.talks.ask("Summarise");
    assert_eq!(set.talks.snapshot().draft, "being typed");
    line(&set, json!({ "type": "run_end", "key": "node:n1", "failure": "the model refused", "answer": "" }));
    let last = set.talks.snapshot().talk.messages.last().cloned().unwrap();
    assert_eq!((last.role, last.text.as_str()), (Role::Notice, "The answer stopped: the model refused."));
    assert_eq!(set.talks.activity_log().last().unwrap().ok, Some(false));
}

#[test]
fn answers_of_several_nodes_are_written_at_once_and_the_one_on_screen_is_shown() {
    let set = ready();
    set.talks.set_focus(Some(&node("n1", None)));
    set.talks.ask("first");
    set.clock.forward(10);
    set.talks.set_focus(Some(&node("n2", None)));
    set.talks.ask("second");
    // n1's answer goes on while n2 is on screen.
    line(&set, json!({ "type": "text", "key": "node:n1", "delta": "for n1" }));
    let shown = set.talks.snapshot();
    assert_eq!(shown.talk.key, "node:n2");
    assert_eq!(shown.talk.streaming, "");
    // The tasks in progress, the longest-running first; the mark beside the node in the tree.
    assert_eq!(shown.tasks.iter().map(|task| task.key.as_str()).collect::<Vec<_>>(), ["node:n1", "node:n2"]);
    assert_eq!(set.talks.task_in_node("n1").map(|task| task.streaming), Some("for n1".to_string()));
    assert!(set.talks.task_in_node("n9").is_none());
    // Stopping one that is not on screen names it.
    set.agent.wire().take();
    set.talks.stop("node:n1");
    set.talks.stop_answer();
    assert_eq!(set.agent.wire().take(), vec![json!({ "type": "abort", "key": "node:n1" }), json!({ "type": "abort", "key": "node:n2" })]);
    // A task the app does not hold went on by itself (after a restart): it is held from its first line.
    line(&set, json!({ "type": "opened", "key": "node:n7", "live": true, "running": true, "focus": { "id": "n7", "path": "Bank/Deals/Seven" } }));
    let task = set.talks.task_in_node("n7").expect("held");
    assert_eq!((task.title(), task.place()), ("Seven".to_string(), "Bank/Deals/Seven".to_string()));
    // While an answer is written, a new conversation, an earlier one or a transfer is not asked.
    set.agent.wire().take();
    set.talks.new_conversation();
    set.talks.transfer(None);
    assert!(set.agent.wire().take().is_empty());
}

#[test]
fn a_task_that_says_nothing_for_two_minutes_is_possibly_stuck_unless_it_waits_for_the_user() {
    let set = ready();
    set.talks.set_focus(Some(&node("n1", None)));
    set.talks.ask("go");
    let task = || set.talks.task_in_node("n1").unwrap();
    assert_eq!(set.talks.health(&task()), TaskHealth::Working);
    set.clock.forward(119);
    assert!(set.talks.tick());
    assert_eq!(set.talks.health(&task()), TaskHealth::Working);
    set.clock.forward(2);
    set.talks.tick();
    assert_eq!(set.talks.health(&task()), TaskHealth::Quiet { seconds: 121 });
    // A sign of life starts the count again; a question to the user is waiting, not silence.
    line(&set, json!({ "type": "tool", "key": "node:n1", "name": "search" }));
    set.talks.tick();
    assert_eq!(set.talks.health(&task()), TaskHealth::Working);
    line(&set, json!({ "type": "confirm", "key": "node:n1", "id": "c1", "summary": "Rename A to B" }));
    set.clock.forward(600);
    set.talks.tick();
    assert_eq!(set.talks.health(&task()), TaskHealth::Waiting);
    line(&set, json!({ "type": "run_end", "key": "node:n1", "answer": "done" }));
    assert!(!set.talks.tick());
}

#[test]
fn a_send_is_asked_every_time_and_the_webs_allowance_is_its_own() {
    let change = PendingConfirmation { id: "c".into(), summary: "Rename".into(), once: false, web: false };
    let send = PendingConfirmation { once: true, ..change.clone() };
    let web = PendingConfirmation { web: true, ..change.clone() };
    let titles = |confirmation: &PendingConfirmation| confirmation.buttons().iter().map(|button| button.title).collect::<Vec<_>>();
    assert_eq!(titles(&change), ["Deny", "Allow All", "Allow"]);
    // Sending: there is no "Allow All", in any wording.
    assert_eq!(titles(&send), ["Deny", "Send"]);
    assert!(!send.offers(ConfirmAnswer::AllowAll) && send.offers(ConfirmAnswer::Allow) && send.offers(ConfirmAnswer::Deny));
    // The web: the wider answer says what it covers.
    assert_eq!(titles(&web), ["Deny", "Allow for This Conversation", "Allow"]);
    assert_eq!((change.title(), send.title(), web.title()), ("The assistant wants to make a change", "The assistant wants to send an email", "The assistant wants to go out to the web"));
    // Every confirmation answers to the keyboard: exactly one button for Return, the approving one, and one for
    // Escape, the refusing one.
    for confirmation in [&change, &send, &web] {
        let buttons = confirmation.buttons();
        let with = |key: Key| buttons.iter().filter(|button| button.key == Some(key)).map(|button| button.answer).collect::<Vec<_>>();
        assert_eq!(with(Key::Return), [ConfirmAnswer::Allow]);
        assert_eq!(with(Key::Escape), [ConfirmAnswer::Deny]);
    }

    let set = ready();
    set.talks.set_focus(Some(&node("n1", None)));
    set.talks.ask("send it");
    line(&set, json!({ "type": "confirm", "key": "node:n1", "id": "c9", "summary": "To: anna@example.com\nSubject: Offer", "once": true }));
    let asked = set.talks.snapshot().talk.confirmation.expect("asked");
    assert!(asked.once && !asked.web);
    assert_eq!(set.talks.snapshot().talk.activity, "Waiting for your approval");
    set.agent.wire().take();
    // The wider answer is not passed on for a send, whoever asks for it: the question stays.
    assert!(!set.talks.answer(&asked, ConfirmAnswer::AllowAll));
    assert!(set.agent.wire().take().is_empty());
    assert!(set.talks.snapshot().talk.confirmation.is_some());
    assert!(set.talks.answer(&asked, ConfirmAnswer::Allow));
    assert_eq!(set.agent.wire().take(), vec![json!({ "type": "confirmed", "id": "c9", "answer": "allow" })]);
    assert!(set.talks.snapshot().talk.confirmation.is_none());
    // The web's wider answer goes as "allow_all": the agent keeps it to the web of that conversation.
    line(&set, json!({ "type": "confirm", "key": "node:n1", "id": "w1", "summary": "Search: rates", "web": true }));
    let asked = set.talks.snapshot().talk.confirmation.expect("asked");
    assert!(asked.web && set.talks.answer(&asked, ConfirmAnswer::AllowAll));
    assert_eq!(set.agent.wire().take(), vec![json!({ "type": "confirmed", "id": "w1", "answer": "allow_all" })]);
}

#[test]
fn a_restart_or_an_exit_cuts_every_answer_and_old_lines_are_not_heard() {
    let set = ready();
    set.talks.set_focus(Some(&node("n1", None)));
    set.talks.ask("one");
    set.talks.set_focus(Some(&node("n2", None)));
    set.talks.ask("two");
    let first = set.agent.wire();
    set.talks.restart();
    assert_eq!(*first.stopped.lock().unwrap(), 1);
    assert_eq!(set.agent.starts(), 2);
    assert_eq!(set.talks.status(), Status::Starting);
    assert!(set.talks.snapshot().tasks.is_empty());
    assert_eq!(set.talks.snapshot().talk.messages.last().unwrap().text, "The assistant was started again: this answer was stopped.");
    // A line of the program that was stopped (generation 1) changes nothing; the new one's is heard.
    set.talks.line(1, r#"{"type":"text","key":"node:n2","delta":"late"}"#);
    assert_eq!(set.talks.snapshot().talk.streaming, "");
    set.talks.exited(1, 1, "an old exit");
    assert_eq!(set.talks.status(), Status::Starting);
    // Stopping and starting each move the generation on: the new program has its own.
    let new = set.agent.generation();
    assert!(new > 1);
    set.talks.line(new, r#"{"type":"ready"}"#);
    assert_eq!(set.talks.status(), Status::Ready);
    // The node on screen is opened again in the new program.
    assert_eq!(set.agent.wire().take()[0], json!({ "type": "open", "focus": { "id": "n2", "path": "Bank/n2" } }));
    // What the app said at the end stays when the agent's history comes.
    set.talks.line(new, &json!({ "type": "opened", "key": "node:n2", "history": [{ "role": "user", "text": "two" }] }).to_string());
    assert_eq!(set.talks.snapshot().talk.messages.iter().map(|message| message.text.as_str()).collect::<Vec<_>>(), ["two", "The assistant was started again: this answer was stopped."]);
    assert_eq!(set.agent.wire().take(), vec![json!({ "type": "past", "key": "node:n2" })]);
    // The program ends by itself: the answer in progress is cut and the reason shown; a fatal line's stays.
    set.talks.ask("three");
    set.talks.exited(new, 9, "");
    assert_eq!(set.talks.status(), Status::Failed("The assistant stopped (status 9).".into()));
    assert!(!set.talks.is_started());
    assert_eq!(set.talks.snapshot().talk.messages.last().unwrap().text, "The assistant stopped: this answer was not finished.");
    // Lines that are not events are not heard at all.
    set.talks.line(new, "not json");
    set.talks.line(new, r#"{"type":"something new"}"#);
    assert_eq!(set.talks.status(), Status::Failed("The assistant stopped (status 9).".into()));
}

#[test]
fn what_the_assistant_did_reaches_the_rest_of_the_application() {
    let set = ready();
    set.talks.set_focus(Some(&node("n1", None)));
    line(&set, json!({ "type": "changed" }));
    line(&set, json!({ "type": "window", "node": "n5" }));
    line(&set, json!({ "type": "window", "node": "" }));
    line(&set, json!({ "type": "transferred", "from": "node:n1", "focus": { "id": "n2", "path": "Bank/n2" } }));
    assert_eq!(*set.ears.heard.lock().unwrap(), ["tree", "window n5", "moved n2"]);
    // A document the agent cannot read itself is read for it, and the refusal's reason goes back too.
    set.agent.wire().take();
    line(&set, json!({ "type": "extract", "id": "x1", "path": "/t/a.pdf" }));
    line(&set, json!({ "type": "extract", "id": "x2", "path": "/t/a.bin" }));
    assert_eq!(set.agent.wire().take(), vec![json!({ "type": "extracted", "id": "x1", "text": "[page 1]\ntext" }), json!({ "type": "extracted", "id": "x2", "error": "This kind of file cannot be read." })]);
    // An error ends an answer that had not begun; a fatal one stops the assistant.
    set.talks.ask("q");
    line(&set, json!({ "type": "error", "key": "node:n1", "message": "Another task is changing this node." }));
    let shown = set.talks.snapshot();
    assert!(!shown.talk.running);
    assert_eq!(shown.talk.messages.last().unwrap().text, "Another task is changing this node.");
    line(&set, json!({ "type": "fatal", "message": "The database is locked." }));
    assert_eq!(set.talks.status(), Status::Failed("The database is locked.".into()));
}

#[test]
fn what_is_on_screen_is_told_once_and_the_log_and_the_prompts_are_bounded() {
    let set = ready();
    set.talks.set_focus(Some(&node("n1", None)));
    set.agent.wire().take();
    let view = json!({ "file": "/t/a.pdf", "page": 3 });
    set.talks.set_view(Some(view.clone()));
    // Scrolling gives many: nothing goes until the application says the view stopped changing.
    assert!(set.agent.wire().take().is_empty());
    set.talks.send_view();
    set.talks.send_view();
    assert_eq!(set.agent.wire().take(), vec![json!({ "type": "view", "view": view })]);
    set.talks.set_mail_selection(Some(json!({ "keys": ["k1"] })));
    set.talks.set_mail_selection(Some(json!({ "keys": ["k1"] })));
    assert_eq!(set.agent.wire().kinds(), ["selected"]);
    // Another node on screen: what it shows is told again, also "nothing".
    set.talks.set_view(None);
    set.agent.wire().take();
    set.talks.set_focus(Some(&node("n2", None)));
    assert_eq!(set.agent.wire().kinds(), ["open", "view", "selected"]);
    // ↑ and ↓ walk the prompts sent and come back to what was being typed.
    set.talks.ask("first");
    line(&set, json!({ "type": "run_end", "key": "node:n2", "answer": "ok" }));
    set.talks.set_draft("typing");
    assert_eq!(set.talks.earlier().as_deref(), Some("first"));
    assert_eq!(set.talks.earlier().as_deref(), Some("an earlier prompt"));
    assert_eq!(set.talks.later().as_deref(), Some("first"));
    assert_eq!(set.talks.later().as_deref(), Some("typing"));
    // The Activity log keeps the newest steps only.
    for n in 0..(ACTIVITY_LIMIT + 5) {
        line(&set, json!({ "type": "activity", "key": "node:n2", "kind": "cli", "command": format!("tree {n}") }));
    }
    assert_eq!(set.talks.activity_log().len(), ACTIVITY_LIMIT);
    assert_eq!(activity_for_tool("save_email"), "Saving an email into a case…");
    assert_eq!(activity_for_tool("a tool of tomorrow"), "Working…");
}

#[test]
fn a_model_is_chosen_kept_and_the_assistant_starts_over_with_it() {
    let set = ready();
    set.talks.choose("anthropic", "claude");
    assert_eq!(set.agent.starts(), 1, "the same choice changes nothing");
    set.talks.choose("ollama", "llama");
    assert_eq!(set.agent.stored.lock().unwrap().len(), 1);
    assert_eq!(set.agent.starts(), 2);
    assert_eq!(set.talks.snapshot().choice.map(|choice| choice.model), Some("llama".to_string()));
    // Hidden and never started: saving the settings starts nothing.
    let quiet = self::set();
    quiet.talks.settings_changed();
    assert_eq!(quiet.agent.starts(), 0);
    assert_eq!(quiet.talks.status(), Status::Stopped);
}

#[test]
fn conversations_of_a_node_are_started_anew_resumed_moved_and_forgotten() {
    let set = ready();
    set.talks.set_focus(Some(&node("n1", None)));
    set.talks.ask("first");
    line(&set, json!({ "type": "run_end", "key": "node:n1", "answer": "done" }));
    // The earlier conversations of the node, as the agent lists them.
    line(&set, json!({ "type": "past", "key": "node:n1", "items": [{ "id": 7, "title": "About the offer", "questions": 3, "started": "2026-12-01T09:00:00.000Z", "ended": "2026-12-01T09:30:00.000Z" }] }));
    let past = set.talks.snapshot().talk.past;
    assert_eq!(past.iter().map(|one| (one.id, one.title.as_str(), one.questions)).collect::<Vec<_>>(), [(7, "About the offer", 3)]);
    set.agent.wire().take();
    // A new conversation empties what is shown; the old one is the agent's to keep.
    set.talks.new_conversation();
    assert!(set.talks.snapshot().talk.messages.is_empty());
    set.talks.resume(&past[0]);
    set.talks.transfer(Some(&node("n2", None)));
    set.talks.transfer(None);
    set.talks.forget(&past[0]);
    assert_eq!(
        set.agent.wire().take(),
        vec![
            json!({ "type": "new", "key": "node:n1" }),
            json!({ "type": "resume", "key": "node:n1", "id": 7 }),
            json!({ "type": "transfer", "key": "node:n1", "to": { "id": "n2", "path": "Bank/n2" } }),
            json!({ "type": "transfer", "key": "node:n1", "to": null }),
            json!({ "type": "forget", "key": "node:n1", "id": 7 }),
        ]
    );
    // Before the assistant is ready none of them is sent.
    let early = self::set();
    early.talks.start();
    early.talks.new_conversation();
    early.talks.resume(&past[0]);
    early.talks.forget(&past[0]);
    assert!(early.agent.wire().take().is_empty());
}
