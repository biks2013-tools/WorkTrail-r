//! The assistant's pane, against a stand-in for its program: no program is started, its lines are given by hand.

use super::*;
use serde_json::{Value, json};
use std::sync::{Arc, Mutex};
use worktrail_gpui::assistant::{self, AssistantDo, AssistantPane};
use worktrail_gpui::keys::Operate;
use worktrail_view::assistant::talks::Agent;
use worktrail_view::assistant::{AssistantCatalog, AssistantChoice, ModelTest, Transport};
use worktrail_view::sheets::AssistantPlacement;

/// Records every line sent to the program.
#[derive(Default)]
struct Wire {
    sent: Mutex<Vec<Value>>,
}

impl Transport for Wire {
    fn send(&self, line: &str) -> Result<(), String> {
        self.sent.lock().unwrap().push(serde_json::from_str(line).map_err(|error| error.to_string())?);
        Ok(())
    }
    fn stop(&self) {}
}

#[derive(Default)]
struct Stand {
    wire: Arc<Wire>,
    generation: Mutex<u64>,
}

impl Agent for Stand {
    fn choice(&self) -> Result<Option<AssistantChoice>, String> {
        Ok(Some(AssistantChoice::new("anthropic", "claude")))
    }
    fn start(&self, generation: u64) -> Result<Arc<dyn Transport>, String> {
        *self.generation.lock().unwrap() = generation;
        Ok(self.wire.clone())
    }
    fn catalog(&self) -> Result<AssistantCatalog, String> {
        Err("no catalog in a test".to_string())
    }
    fn test(&self, _: &str, _: &str) -> ModelTest {
        ModelTest { ok: true, message: "ok".to_string(), ms: 1 }
    }
    fn store(&self, _: &AssistantChoice) -> Result<(), String> {
        Ok(())
    }
    fn extract(&self, _: &str) -> Result<String, String> {
        Err("not in a test".to_string())
    }
}

impl Stand {
    fn took(&self) -> Vec<Value> {
        std::mem::take(&mut self.wire.sent.lock().unwrap())
    }
}

struct On {
    window: WindowHandle<Root>,
    shell: Entity<Shell>,
    stand: Arc<Stand>,
}

impl On {
    /// A line of the program.
    fn says(&self, line: Value, cx: &mut TestAppContext) {
        let generation = *self.stand.generation.lock().unwrap();
        cx.update(|cx| self.shell.read(cx).desk_for_test().assistant().line(generation, &line.to_string()));
        self.look(cx);
    }

    /// Lets the window and the pane take what is new and draw it.
    fn look(&self, cx: &mut TestAppContext) {
        for _ in 0..3 {
            cx.run_until_parked();
            settle(self.window, &self.shell, cx);
            let pane = cx.update(|cx| self.shell.read(cx).pane_for_test(cx));
            if let Some(pane) = pane {
                let _ = cx.update_window(self.window.into(), |_, window, cx| {
                    pane.update(cx, |pane, cx| pane.look(cx));
                    window.render_frame(cx);
                });
            }
        }
    }

    fn act(&self, cx: &mut TestAppContext, act: impl FnOnce(&mut gpui_kit::Window, &mut gpui_kit::App)) {
        cx.update_window(self.window.into(), |_, window, cx| act(window, cx)).unwrap();
        self.look(cx);
    }

    fn placement(&self, cx: &mut TestAppContext) -> AssistantPlacement {
        cx.update(|cx| self.shell.read(cx).model().view().assistant_placement)
    }
}

fn label(window: &mut gpui_kit::Window, id: &str) -> String {
    window.find(id.to_string()).label().unwrap_or_default().to_string()
}

#[gpui_kit::test]
fn the_assistant_is_asked_answers_asks_before_a_change_and_logs_its_steps(cx: &mut TestAppContext) {
    let bench = Bench::new("assistant-pane");
    bench.run(&["init"]);
    let node = bench.node("/", "Case", "project");
    let stand = Arc::new(Stand::default());
    let (window, shell) = open_with(&bench, Some(stand.clone()), cx);
    let on = On { window, shell, stand };
    settle(window, &on.shell, cx);
    on.act(cx, |window, cx| window.click(format!("node-{node}"), cx));
    // Hidden to begin with; the toolbar's button shows it in the side panel, where it starts.
    assert_eq!(on.placement(cx), AssistantPlacement::Hidden);
    on.act(cx, |window, cx| {
        assert!(window.try_find("assistant").is_none());
        window.click("toolbar-assistant", cx);
    });
    assert_eq!(on.placement(cx), AssistantPlacement::Panel);
    on.act(cx, |window, _| assert_eq!(label(window, "assistant-state"), "Starting the assistant…"));
    on.says(json!({ "type": "ready", "provider": "anthropic", "model": "claude" }), cx);
    let opened = on.stand.took();
    assert!(opened.iter().any(|line| line["type"] == "open" && line["focus"]["id"] == node.as_str()), "{opened:?}");
    on.act(cx, |window, cx| {
        assert_eq!(label(window, "assistant-title"), "Case · Case");
        assert!(label(window, "assistant-empty").starts_with("Ask about this project"));
        // A question: typed, and sent with Return.
        window.click("assistant-input", cx);
        window.input("What is new?", cx);
        window.press("enter", cx);
    });
    let asked = on.stand.took();
    assert_eq!(asked.iter().filter(|line| line["type"] == "ask").map(|line| line["text"].clone()).collect::<Vec<_>>(), [json!("What is new?")]);
    let key = format!("node:{node}");
    on.act(cx, |window, _| {
        assert_eq!(label(window, "assistant-message-0"), "you: What is new?");
        assert_eq!(label(window, "assistant-activity"), "Thinking…");
        assert_eq!(label(window, "assistant-tasks"), "Tasks (1)");
        assert_eq!(window.find(format!("task-mark-{node}")).label(), Some("The assistant is working here"));
        assert_eq!(label(window, "assistant-stop"), "Stop");
    });
    on.says(json!({ "type": "tool", "key": key, "name": "read_email" }), cx);
    on.act(cx, |window, _| assert_eq!(label(window, "assistant-activity"), "Reading an email…"));
    on.says(json!({ "type": "text", "key": key, "delta": "Two emails." }), cx);
    on.act(cx, |window, _| assert_eq!(label(window, "assistant-streaming"), "Two emails."));
    // A change is asked about: Escape with the keys in the pane denies it; Return allows the next one.
    on.says(json!({ "type": "confirm", "key": key, "id": "c1", "summary": "Rename A to B" }), cx);
    on.act(cx, |window, cx| {
        assert_eq!(label(window, "approval"), "The assistant wants to make a change");
        assert_eq!(label(window, "approval-summary"), "Rename A to B");
        assert_eq!(window.find(format!("task-mark-{node}")).label(), Some("The assistant waits for your approval here"));
        // The keys are still in the input, where the question was sent: Escape there answers no.
        window.press("escape", cx);
    });
    let answered = on.stand.took();
    assert!(answered.iter().any(|line| line["id"] == "c1" && line.to_string().contains("deny")), "{answered:?}");
    on.says(json!({ "type": "confirm", "key": key, "id": "c2", "summary": "Rename B to C" }), cx);
    on.act(cx, |window, cx| {
        assert_eq!(window.find("approval-all").label(), Some("Allow All"));
        // A Return of a message being typed approves nothing.
        window.click("assistant-input", cx);
        window.input("and then", cx);
        window.press("enter", cx);
    });
    assert!(on.stand.took().iter().all(|line| line["id"] != "c2"), "a typed Return answered the question");
    on.act(cx, |window, cx| {
        assert_eq!(label(window, "approval"), "The assistant wants to make a change");
        // ⌘Return in the input approves.
        window.press("cmd-enter", cx);
    });
    let answered = on.stand.took();
    assert!(answered.iter().any(|line| line["id"] == "c2" && line.to_string().contains("\"allow\"")), "{answered:?}");
    // Sending an email: no "Allow All"; the web: its own wider answer. With the keys in the pane, Return answers too.
    on.says(json!({ "type": "confirm", "key": key, "id": "c3", "summary": "To: anna@example.com", "once": true }), cx);
    on.act(cx, |window, _| {
        assert_eq!(label(window, "approval"), "The assistant wants to send an email");
        assert!(window.try_find("approval-all").is_none());
        assert_eq!(label(window, "approval-allow"), "Send");
    });
    on.act(cx, |window, cx| window.click("approval-deny", cx));
    on.says(json!({ "type": "confirm", "key": key, "id": "c4", "summary": "Search: rates", "web": true }), cx);
    on.act(cx, |window, cx| {
        assert_eq!(label(window, "approval"), "The assistant wants to go out to the web");
        assert_eq!(label(window, "approval-all"), "Allow for This Conversation");
        window.click("approval-deny", cx);
    });
    on.says(json!({ "type": "run_end", "key": key, "answer": "Three emails." }), cx);
    on.act(cx, |window, cx| {
        // The message typed meanwhile was sent as one more question; then the answer.
        assert_eq!(label(window, "assistant-message-1"), "you: and then");
        assert_eq!(label(window, "assistant-message-2"), "assistant: Three emails.");
        assert!(window.try_find(format!("task-mark-{node}")).is_none());
        assert_eq!(label(window, "assistant-tasks"), "Tasks");
        // ↑ on the first line brings back the prompt sent before.
        window.click("assistant-input", cx);
        window.press("up", cx);
    });
    cx.update(|cx| assert_eq!(on.shell.read(cx).desk_for_test().assistant().snapshot().draft, "and then"));
    // The tasks and the earlier conversations, each in its own card.
    on.act(cx, |window, cx| window.click("assistant-tasks", cx));
    on.act(cx, |window, cx| {
        assert_eq!(label(window, "tasks-title"), "No task is in progress");
        window.click("assistant-history", cx);
    });
    on.says(json!({ "type": "past", "key": key, "items": [{ "id": 7, "title": "Offer", "questions": 2, "started": "2026-12-01T10:00:00Z" }] }), cx);
    on.act(cx, |window, cx| {
        assert!(window.try_find("tasks-title").is_none());
        assert_eq!(label(window, "past-0"), "Offer · 2 questions");
        window.click("past-delete-0", cx);
    });
    on.act(cx, |window, cx| {
        assert_eq!(label(window, "asked-title"), "Delete this conversation?");
        window.press("escape", cx);
    });
    on.act(cx, |window, _| assert!(window.try_find("asked-title").is_none()));
    assert!(on.stand.took().iter().all(|line| line["type"] != "forget"), "Escape deletes nothing");
    // The Activity tab: the steps, the details of one, Clear.
    on.act(cx, |window, cx| window.click("assistant-tab", cx));
    on.act(cx, |window, cx| {
        assert_eq!(label(window, "assistant-tab"), "Conversation");
        assert_eq!(label(window, "activity-0"), "You asked: What is new?");
        window.click("activity-clear", cx);
    });
    on.act(cx, |window, _| assert_eq!(label(window, "activity-none"), "Nothing yet"));
    // Kept for the next start: the Activity tab.
    let store = cx.update(|cx| cx.global::<worktrail_gpui::keys::Keys>().store());
    assert_eq!(worktrail_view::memory::Store::text(&*store, assistant::TAB_KEY).as_deref(), Some("activity"));
    on.act(cx, |window, cx| window.dispatch_action(Box::new(Operate::of(ShortcutAction::AssistantActivity)), cx));
    on.act(cx, |window, _| assert!(window.try_find("assistant-message-0").is_some()));
    // The toolbar's button hides it.
    on.act(cx, |window, cx| window.click("toolbar-assistant", cx));
    assert_eq!(on.placement(cx), AssistantPlacement::Hidden);
    on.act(cx, |window, _| assert!(window.try_find("assistant").is_none()));
}

#[gpui_kit::test]
fn the_assistant_has_a_window_of_its_own_and_opens_the_windows_it_asks_for(cx: &mut TestAppContext) {
    let bench = Bench::new("assistant-window");
    bench.run(&["init"]);
    let node = bench.node("/", "Case", "project");
    let other = bench.node("/", "Other", "project");
    let stand = Arc::new(Stand::default());
    let (window, shell) = open_with(&bench, Some(stand.clone()), cx);
    let on = On { window, shell, stand };
    settle(window, &on.shell, cx);
    on.act(cx, |window, cx| window.click(format!("node-{node}"), cx));
    let owner = cx.update(|cx| on.shell.read(cx).model().id.clone());
    // From the Assistant menu's command: its own window, and the panel goes.
    on.act(cx, |window, cx| window.dispatch_action(Box::new(Operate::of(ShortcutAction::AssistantWindow)), cx));
    assert_eq!(on.placement(cx), AssistantPlacement::Window);
    let (page, pane): (WindowHandle<Root>, Entity<AssistantPane>) = cx.update(|cx| assistant::of(&owner, cx)).expect("its own window is open");
    // One window for it, however often the window looked meanwhile.
    for _ in 0..3 {
        on.look(cx);
    }
    assert_eq!(cx.update(|cx| cx.windows().len()), 2, "the main window and the assistant's");
    on.act(cx, |window, _| assert!(window.try_find("assistant-panel").is_none()));
    on.says(json!({ "type": "ready", "provider": "anthropic", "model": "claude" }), cx);
    let _ = (page, pane);
    // The window of the moment: pinning makes it again, with its new kind.
    let in_page = |cx: &mut TestAppContext, act: &mut dyn FnMut(&mut gpui_kit::Window, &mut gpui_kit::App)| {
        let (page, pane) = cx.update(|cx| assistant::of(&owner, cx)).expect("its own window is open");
        cx.update_window(page.into(), |_, window, cx| {
            pane.update(cx, |pane, cx| pane.look(cx));
            act(window, cx);
        })
        .unwrap();
        for _ in 0..3 {
            cx.run_until_parked();
            settle(window, &on.shell, cx);
        }
        if let Some((page, _)) = cx.update(|cx| assistant::of(&owner, cx)) {
            let _ = cx.update_window(page.into(), |_, window, cx| window.render_frame(cx));
        }
    };
    in_page(cx, &mut |window, cx| {
        assert_eq!(window.find("assistant").label(), Some("The assistant in its own window"));
        assert_eq!(label(window, "assistant-model"), "claude");
        window.click("assistant-pin", cx);
    });
    in_page(cx, &mut |window, _| assert_eq!(label(window, "assistant-pin"), "Pinned"));
    let store = cx.update(|cx| cx.global::<worktrail_gpui::keys::Keys>().store());
    assert_eq!(worktrail_view::memory::Store::flag(&*store, assistant::PINNED_KEY), Some(true));
    // Moving the conversation to another node: chosen in the pane's sheet, sent with Return.
    in_page(cx, &mut |window, cx| window.click("assistant-move", cx));
    in_page(cx, &mut |window, cx| {
        assert_eq!(label(window, "asked-title"), "Move this conversation to another node");
        assert!(window.find("asked-yes").label().is_some());
        window.click("move-node-0", cx);
    });
    in_page(cx, &mut |window, cx| {
        assert_eq!(label(window, "move-node-0"), "Other · chosen");
        window.press("enter", cx);
    });
    let moved = on.stand.took();
    assert!(moved.iter().any(|line| line["type"] == "transfer" && line.to_string().contains(other.as_str())), "{moved:?}");
    // "Put Back": the panel again, and the window closes.
    in_page(cx, &mut |window, cx| window.click("assistant-back", cx));
    on.look(cx);
    assert_eq!(on.placement(cx), AssistantPlacement::Panel);
    cx.run_until_parked();
    assert!(cx.update(|cx| assistant::of(&owner, cx)).is_none());
    on.act(cx, |window, _| assert!(window.try_find("assistant-panel").is_some()));
    // The pane's "…" menu puts it in its own window again.
    on.act(cx, |window, cx| window.dispatch_action(Box::new(AssistantDo { what: "window".into() }), cx));
    assert_eq!(on.placement(cx), AssistantPlacement::Window);
    assert!(cx.update(|cx| assistant::of(&owner, cx)).is_some());
    // The assistant asks for a window on a node: a second main window opens on it.
    let before = cx.update(|cx| on.shell.read(cx).desk_for_test().open().len());
    on.says(json!({ "type": "window", "node": other }), cx);
    cx.run_until_parked();
    assert_eq!(cx.update(|cx| on.shell.read(cx).desk_for_test().open().len()), before + 1);
    // The main window closes: its assistant window goes with it.
    let shell = on.shell.clone();
    drop(on);
    drop(shell);
    cx.update_window(window.into(), |_, window, _| window.remove_window()).unwrap();
    cx.run_until_parked();
    assert!(cx.update(|cx| assistant::of(&owner, cx)).is_none());
}

#[gpui_kit::test]
fn the_assistants_menus_and_buttons_each_reach_its_program(cx: &mut TestAppContext) {
    let bench = Bench::new("assistant-menus");
    bench.run(&["init"]);
    let node = bench.node("/", "Case", "project");
    bench.node("/", "Other", "project");
    let stand = Arc::new(Stand::default());
    let (window, shell) = open_with(&bench, Some(stand.clone()), cx);
    let on = On { window, shell, stand };
    settle(window, &on.shell, cx);
    on.act(cx, |window, cx| window.click(format!("node-{node}"), cx));
    on.act(cx, |window, cx| window.click("toolbar-assistant", cx));
    on.says(json!({ "type": "ready", "provider": "anthropic", "model": "claude" }), cx);
    on.stand.took();
    let key = format!("node:{node}");
    // Send: off while nothing is written.
    on.act(cx, |window, cx| {
        assert!(window.find("assistant-send").label().is_some());
        window.click("assistant-send", cx);
    });
    assert!(on.stand.took().iter().all(|line| line["type"] != "ask"));
    // Two questions; ↑ twice and ↓ once walk through them.
    for asked in ["first", "second"] {
        on.act(cx, |window, cx| {
            window.click("assistant-input", cx);
            window.input(asked, cx);
            window.press("enter", cx);
        });
        on.says(json!({ "type": "run_end", "key": key, "answer": "ok" }), cx);
    }
    on.act(cx, |window, cx| {
        window.click("assistant-input", cx);
        window.press("up", cx);
        window.press("up", cx);
        window.press("down", cx);
    });
    cx.update(|cx| assert_eq!(on.shell.read(cx).desk_for_test().assistant().snapshot().draft, "second"));
    // New conversation from the menu's command; from the header's button.
    on.act(cx, |window, cx| window.dispatch_action(Box::new(Operate::of(ShortcutAction::NewConversation)), cx));
    assert!(on.stand.took().iter().any(|line| line["type"] == "new"));
    on.act(cx, |window, cx| window.click("assistant-new", cx));
    assert!(on.stand.took().iter().any(|line| line["type"] == "new"));
    // A task: its row, its Stop; Stop the Answer from the menu's command.
    on.act(cx, |window, cx| {
        window.click("assistant-input", cx);
        window.input("long", cx);
        window.press("enter", cx);
    });
    on.act(cx, |window, cx| window.dispatch_action(Box::new(Operate::of(ShortcutAction::AssistantTasks)), cx));
    on.act(cx, |window, cx| {
        assert!(window.find("task-0").label().is_some_and(|said| said.starts_with("Case · on screen") && said.contains("long")), "{:?}", window.find("task-0").label());
        window.click("task-stop-0", cx);
    });
    assert!(on.stand.took().iter().any(|line| line["type"] == "abort"));
    on.says(json!({ "type": "run_end", "key": key, "failure": "stopped", "answer": "" }), cx);
    on.act(cx, |window, cx| {
        window.click("assistant-input", cx);
        window.input("again", cx);
        window.press("enter", cx);
    });
    on.act(cx, |window, cx| window.dispatch_action(Box::new(Operate::of(ShortcutAction::StopAnswer)), cx));
    assert!(on.stand.took().iter().any(|line| line["type"] == "abort"));
    on.says(json!({ "type": "run_end", "key": key, "failure": "stopped", "answer": "" }), cx);
    // Earlier conversations from the menu's command; one opened again.
    on.act(cx, |window, cx| window.dispatch_action(Box::new(Operate::of(ShortcutAction::AssistantHistory)), cx));
    on.says(json!({ "type": "past", "key": key, "items": [{ "id": 3, "title": "Older", "questions": 1, "started": "2026-12-01T10:00:00Z" }] }), cx);
    on.act(cx, |window, cx| window.click("past-open-0", cx));
    assert!(on.stand.took().iter().any(|line| line["type"] == "resume"));
    // A step with its details: a double click on its row shows them.
    on.says(json!({ "type": "activity", "key": key, "kind": "tool_end", "name": "read_email", "ok": true, "ms": 12, "output": "the email's text", "id": "t1" }), cx);
    // The Activity tab's switches are kept; Copy puts the log on the clipboard.
    on.act(cx, |window, cx| window.click("assistant-tab", cx));
    let step = cx.update_window(window.into(), |_, window, _| (0..20).find(|ix| window.try_find(format!("activity-toggle-{ix}")).is_some())).unwrap().expect("a step with details");
    on.act(cx, |window, cx| {
        assert!(window.try_find(format!("activity-detail-{step}")).is_none());
        window.click(format!("activity-{step}"), cx);
        window.double_click(format!("activity-{step}"), cx);
    });
    on.act(cx, |window, _| assert!(window.find(format!("activity-detail-{step}")).label().is_some_and(|said| !said.is_empty())));
    on.act(cx, |window, cx| {
        window.click("activity-cli", cx);
        window.click("activity-follow", cx);
        window.click("activity-copy", cx);
    });
    let store = cx.update(|cx| cx.global::<worktrail_gpui::keys::Keys>().store());
    assert_eq!(worktrail_view::memory::Store::flag(&*store, assistant::CLI_KEY), Some(false));
    assert_eq!(worktrail_view::memory::Store::flag(&*store, assistant::FOLLOW_KEY), Some(false));
    assert!(cx.read_from_clipboard().and_then(|item| item.text()).is_some_and(|text| text.contains("first")));
    // The prompts sent are kept for the next start.
    assert!(wortrail_kept(&*store).contains(&"second".to_string()));
    // The ready prompts: offered in an empty conversation and in the menu beside the input; one is asked at once.
    on.act(cx, |window, cx| window.click("assistant-tab", cx));
    on.act(cx, |window, cx| window.click("assistant-new", cx));
    on.stand.took();
    on.look(cx);
    on.act(cx, |_, _| {});
    on.act(cx, |window, cx| {
        assert!(window.try_find("assistant-prompt-0").is_some(), "the built-in starts are offered");
        window.dispatch_action(Box::new(AssistantDo { what: "ask:0".into() }), cx);
    });
    assert!(on.stand.took().iter().any(|line| line["type"] == "ask"));
    on.says(json!({ "type": "run_end", "key": key, "answer": "ok" }), cx);
    // A task in another node: its row takes the window there. The web's question answers Return with the keys in the
    // pane. "Prompts of This Project…" asks the main window for the project's settings.
    on.act(cx, |window, cx| {
        window.click("assistant-input", cx);
        window.input("in Case", cx);
        window.press("enter", cx);
    });
    on.says(json!({ "type": "confirm", "key": key, "id": "w9", "summary": "Search: rates", "web": true }), cx);
    on.act(cx, |window, cx| {
        window.click("assistant-title", cx);
        window.press("enter", cx);
    });
    assert!(on.stand.took().iter().any(|line| line["id"] == "w9" && line.to_string().contains("\"allow\"")));
    on.act(cx, |window, cx| window.dispatch_action(Box::new(AssistantDo { what: "project-prompts".into() }), cx));
    on.act(cx, |window, cx| {
        assert!(window.find("form-title").label().is_some_and(|title| title.contains("Settings")), "{:?}", window.find("form-title").label());
        window.press("escape", cx);
    });
    on.act(cx, |window, cx| window.click("tab-notes", cx));
    let elsewhere = cx.update(|cx| on.shell.read(cx).model().view().roots.iter().find(|root| root.id != node).map(|root| root.id.clone()));
    if let Some(elsewhere) = elsewhere {
        on.act(cx, |window, cx| window.click(format!("node-{elsewhere}"), cx));
        on.act(cx, |window, cx| window.click("assistant-tasks", cx));
        on.act(cx, |window, cx| window.click("task-0", cx));
        cx.update(|cx| assert_eq!(on.shell.read(cx).model().view().selection.as_deref(), Some(node.as_str())));
    }
    on.says(json!({ "type": "run_end", "key": key, "answer": "ok" }), cx);
    // "Prompts of the Application…" and "Providers and Keys…" open Settings.
    let before = cx.update(|cx| cx.windows().len());
    on.act(cx, |window, cx| window.dispatch_action(Box::new(AssistantDo { what: "settings".into() }), cx));
    cx.run_until_parked();
    assert_eq!(cx.update(|cx| cx.windows().len()), before + 1);
}

fn wortrail_kept(store: &dyn worktrail_view::memory::Store) -> Vec<String> {
    store.list(worktrail_view::assistant::talks::HISTORY_KEY).unwrap_or_default()
}
