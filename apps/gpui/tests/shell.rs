//! The main window, without a screen: a real tree in a temporary folder, the real commands in process, clicks and
//! keys through the window. Never the user's tree, home or mailbox.

use gpui_kit::base::Root;
use gpui_kit::test::TestWindowExt;
use gpui_kit::{AppContext, Entity, TestAppContext, WindowHandle, px, size};
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use worktrail::{Engine, Given};
use worktrail_gpui::shell::{self, NodeDo, RowDo, Shell, Shown};
use worktrail_gpui::start;

static NEXT: AtomicUsize = AtomicUsize::new(0);

struct Bench {
    base: PathBuf,
    engine: Engine,
}

impl Bench {
    fn new(name: &str) -> Bench {
        let base = std::env::temp_dir().join(format!("worktrail-gpui-{}-{}-{name}", std::process::id(), NEXT.fetch_add(1, Ordering::SeqCst)));
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(base.join("tree")).unwrap();
        std::fs::create_dir_all(base.join("home")).unwrap();
        std::fs::create_dir_all(base.join("meetings")).unwrap();
        std::fs::create_dir_all(base.join("mail")).unwrap();
        std::fs::copy(concat!(env!("CARGO_MANIFEST_DIR"), "/../../test_scripts/fake-mail.cjs"), base.join("mail/fake-mail.cjs")).unwrap();
        std::fs::set_permissions(base.join("mail/fake-mail.cjs"), std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
        let base = base.canonicalize().unwrap();
        let text = |name: &str| base.join(name).to_string_lossy().into_owned();
        let engine = Engine { env: vec![("WORKTRAIL_ROOT".into(), text("tree")), ("WORKTRAIL_MEETINGS_DIR".into(), text("meetings")), ("WORKTRAIL_MAIL_COMMAND".into(), text("mail/fake-mail.cjs")), ("PATH".into(), std::env::var("PATH").unwrap_or_default())], home_dir: text("home"), cwd: text(""), program: None };
        Bench { base, engine }
    }

    fn engine(&self) -> Engine {
        Engine { env: self.engine.env.clone(), home_dir: self.engine.home_dir.clone(), cwd: self.engine.cwd.clone(), program: None }
    }

    fn run(&self, arguments: &[&str]) -> serde_json::Value {
        let arguments: Vec<String> = arguments.iter().map(|one| one.to_string()).collect();
        self.engine.json(&arguments, &Given::default()).unwrap_or_else(|error| panic!("{arguments:?}: {}", error.message))
    }

    /// A command given `input` on its standard input.
    fn run_with(&self, arguments: &[&str], input: &str) -> serde_json::Value {
        let arguments: Vec<String> = arguments.iter().map(|one| one.to_string()).collect();
        let given = Given { input: worktrail::Input::Text(input), ..Given::default() };
        self.engine.json(&arguments, &given).unwrap_or_else(|error| panic!("{arguments:?}: {}", error.message))
    }

    fn node(&self, parent: &str, title: &str, kind: &str) -> String {
        self.run(&["node", "add", parent, title, "--kind", kind])["id"].as_str().unwrap().to_string()
    }
}

impl Drop for Bench {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.base);
    }
}

fn open(bench: &Bench, cx: &mut TestAppContext) -> (WindowHandle<Root>, Entity<Shell>) {
    open_with(bench, None, cx)
}

/// `agent`: a stand-in for the assistant's program.
fn open_with(bench: &Bench, agent: Option<std::sync::Arc<dyn worktrail_view::assistant::talks::Agent>>, cx: &mut TestAppContext) -> (WindowHandle<Root>, Entity<Shell>) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        worktrail_gpui::looks::init(cx);
        shell::bind_keys(cx);
    });
    let started = start::start_with(bench.engine(), &[], agent).unwrap();
    cx.update(|cx| {
        worktrail_gpui::keys::init(started.store.clone(), cx);
        worktrail_gpui::settings::init(started.commands.clone(), started.desk.clone(), started.home.clone(), cx);
    });
    let mut content = None;
    let window = cx.open_window(size(px(1180.), px(760.)), |window, cx| {
        let view = cx.new(|cx| Shell::new(started.desk.clone(), &started.desk.next_window(), started.home.clone(), window, cx));
        content = Some(view.clone());
        Root::new(view, window, cx)
    });
    (window, content.unwrap())
}

/// Lets the window's work end and draws what it left.
fn settle(window: WindowHandle<Root>, shell: &Entity<Shell>, cx: &mut TestAppContext) {
    cx.update_window(window.into(), |_, window, cx| {
        shell.update(cx, |shell, cx| shell.settle(cx));
        window.render_frame(cx);
        // A form or a question appears a frame after the model has it; its work may have started another.
        shell.update(cx, |shell, cx| shell.settle(cx));
        window.render_frame(cx);
    })
    .unwrap();
    // Nothing a test does is meant to fail, unless it says so: a message of the model is a failure of the test.
    cx.update(|cx| assert_eq!(shell.read(cx).model().view().error_message, None));
}

/// A step the model is expected to refuse: the window's work ends and its message is returned.
fn refused(window: WindowHandle<Root>, shell: &Entity<Shell>, cx: &mut TestAppContext, act: impl FnOnce(&mut gpui_kit::Window, &mut gpui_kit::App)) -> String {
    cx.update_window(window.into(), |_, window, cx| {
        act(window, cx);
        for _ in 0..2 {
            shell.update(cx, |shell, cx| shell.settle(cx));
            window.render_frame(cx);
        }
    })
    .unwrap();
    cx.update(|cx| shell.read(cx).model().view().error_message.expect("the model refused"))
}

#[gpui_kit::test]
fn the_explorer_shows_the_tree_and_a_click_shows_the_node(cx: &mut TestAppContext) {
    let bench = Bench::new("explorer");
    bench.run(&["init"]);
    let clients = bench.node("/", "Πελάτες", "folder");
    let alpha = bench.node(&format!("@{clients}"), "Έργο Άλφα", "project");
    bench.run(&["note", "add", &format!("@{alpha}"), "Πρώτη σημείωση"]);
    let (window, shell) = open(&bench, cx);
    settle(window, &shell, cx);
    cx.update_window(window.into(), |_, window, cx| {
        assert_eq!(window.find(format!("node-{clients}")).label(), Some("Πελάτες"));
        assert_eq!(window.find(format!("node-{alpha}")).label(), Some("Έργο Άλφα"));
        assert!(window.try_find("node-title").is_none());
        window.click(format!("node-{alpha}"), cx);
    })
    .unwrap();
    settle(window, &shell, cx);
    cx.update_window(window.into(), |_, window, cx| {
        assert_eq!(window.find("node-title").label(), Some("Έργο Άλφα"));
        assert_eq!(shell.read(cx).model().view().selection.as_deref(), Some(alpha.as_str()));
        assert!(shell.read(cx).model().view().notes.contains("Πρώτη σημείωση"));
    })
    .unwrap();
}

#[gpui_kit::test]
fn the_arrow_keys_walk_the_explorer(cx: &mut TestAppContext) {
    let bench = Bench::new("arrows");
    bench.run(&["init"]);
    let first = bench.node("/", "First", "folder");
    let second = bench.node("/", "Second", "folder");
    let (window, shell) = open(&bench, cx);
    settle(window, &shell, cx);
    cx.update_window(window.into(), |_, window, cx| window.click(format!("node-{first}"), cx)).unwrap();
    settle(window, &shell, cx);
    cx.update_window(window.into(), |_, window, cx| window.press("down", cx)).unwrap();
    settle(window, &shell, cx);
    cx.update(|cx| assert_eq!(shell.read(cx).model().view().selection.as_deref(), Some(second.as_str())));
    cx.update_window(window.into(), |_, window, cx| window.press("up", cx)).unwrap();
    settle(window, &shell, cx);
    cx.update(|cx| assert_eq!(shell.read(cx).model().view().selection.as_deref(), Some(first.as_str())));
}

#[gpui_kit::test]
fn a_removal_asks_first_and_answers_to_escape_and_return(cx: &mut TestAppContext) {
    let bench = Bench::new("removal");
    bench.run(&["init"]);
    let node = bench.node("/", "To go", "folder");
    let (window, shell) = open(&bench, cx);
    settle(window, &shell, cx);
    cx.update_window(window.into(), |_, window, cx| window.click(format!("node-{node}"), cx)).unwrap();
    settle(window, &shell, cx);
    // Escape: the question goes, the node stays.
    cx.update_window(window.into(), |_, window, cx| window.click("remove-node", cx)).unwrap();
    settle(window, &shell, cx);
    cx.update_window(window.into(), |_, window, cx| {
        assert_eq!(window.find("confirmation-title").label(), Some("Move “To go” to the trash?"));
        window.press("escape", cx);
    })
    .unwrap();
    settle(window, &shell, cx);
    cx.update_window(window.into(), |_, window, _| assert!(window.try_find("confirmation-title").is_none())).unwrap();
    assert!(bench.base.join("tree/To go").is_dir());
    // Return: it goes to the trash of the tree, where nothing is erased.
    cx.update_window(window.into(), |_, window, cx| window.click("remove-node", cx)).unwrap();
    settle(window, &shell, cx);
    cx.update_window(window.into(), |_, window, cx| window.press("enter", cx)).unwrap();
    settle(window, &shell, cx);
    cx.update_window(window.into(), |_, window, _| {
        assert!(window.try_find("confirmation-title").is_none());
        assert!(window.try_find(format!("node-{node}")).is_none());
    })
    .unwrap();
    assert!(!bench.base.join("tree/To go").exists());
    assert!(std::fs::read_dir(bench.base.join("tree/.trash")).unwrap().count() > 0);
}

#[gpui_kit::test]
fn a_tab_lists_the_documents_and_a_click_shows_one(cx: &mut TestAppContext) {
    let bench = Bench::new("documents");
    bench.run(&["init"]);
    let node = bench.node("/", "Case", "project");
    let source = bench.base.join("Προσφορά.md");
    std::fs::write(&source, "# Προσφορά\n\nΚείμενο.\n").unwrap();
    bench.run(&["doc", "add", &format!("@{node}"), &source.to_string_lossy()]);
    let (window, shell) = open(&bench, cx);
    settle(window, &shell, cx);
    cx.update_window(window.into(), |_, window, cx| window.click(format!("node-{node}"), cx)).unwrap();
    settle(window, &shell, cx);
    cx.update_window(window.into(), |_, window, cx| window.click("tab-documents", cx)).unwrap();
    settle(window, &shell, cx);
    cx.update_window(window.into(), |_, window, cx| {
        assert_eq!(window.find("document-0").label(), Some("Προσφορά.md"));
        window.click("document-0", cx);
    })
    .unwrap();
    // The file is read away from the window's thread.
    cx.run_until_parked();
    cx.update_window(window.into(), |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(window.find("shown-title").label(), Some("Προσφορά.md"));
        match shell.read(cx).shown() {
            // Markdown, drawn a piece at a time.
            Some(Shown::Text { content, .. }) => {
                assert!(content.blocks.is_some() && !content.text.is_empty());
                assert!(window.find("text").label().is_some_and(|said| said.ends_with("pieces")));
            }
            _ => panic!("the document is not shown as text"),
        }
    })
    .unwrap();
}

#[gpui_kit::test]
fn with_no_folder_set_the_window_asks_for_one(cx: &mut TestAppContext) {
    let mut bench = Bench::new("rootless");
    bench.engine.env.retain(|(name, _)| name != "WORKTRAIL_ROOT");
    let (window, shell) = open(&bench, cx);
    settle(window, &shell, cx);
    cx.update_window(window.into(), |_, window, _| {
        assert!(window.try_find("choose-root").is_some());
        assert!(window.try_find("explorer").is_none());
    })
    .unwrap();
    // The tool's folder was made by the application here: for the user alone.
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(bench.base.join("home/.tool-agents/worktrail")).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o700);
    }
}

#[gpui_kit::test]
fn a_question_takes_return_and_escape_from_a_field_that_had_the_keys(cx: &mut TestAppContext) {
    let bench = Bench::new("focus");
    bench.run(&["init"]);
    let node = bench.node("/", "Kept", "folder");
    let (window, shell) = open(&bench, cx);
    settle(window, &shell, cx);
    cx.update_window(window.into(), |_, window, cx| window.click(format!("node-{node}"), cx)).unwrap();
    settle(window, &shell, cx);
    for (key, stays) in [("escape", true), ("enter", false)] {
        cx.update_window(window.into(), |_, window, cx| {
            window.click("note", cx);
            window.input("γράφω", cx);
            assert!(shell.read(cx).note_focused(window, cx));
            window.click("remove-node", cx);
        })
        .unwrap();
        settle(window, &shell, cx);
        cx.update_window(window.into(), |_, window, cx| {
            assert!(window.try_find("confirmation-title").is_some());
            window.press(key, cx);
        })
        .unwrap();
        settle(window, &shell, cx);
        cx.update_window(window.into(), |_, window, _| assert!(window.try_find("confirmation-title").is_none(), "{key} did not answer")).unwrap();
        assert_eq!(bench.base.join("tree/Kept").is_dir(), stays, "{key}");
    }
}

#[gpui_kit::test]
fn two_rows_with_one_title_show_each_its_own_file(cx: &mut TestAppContext) {
    let bench = Bench::new("titles");
    bench.run(&["init"]);
    let node = bench.node("/", "Case", "project");
    for (folder, text) in [("a", "first"), ("b", "second")] {
        let source = bench.base.join(folder);
        std::fs::create_dir_all(&source).unwrap();
        std::fs::write(source.join("same.txt"), text).unwrap();
        bench.run(&["file", "add", &format!("@{node}"), &source.to_string_lossy()]);
    }
    let (window, shell) = open(&bench, cx);
    settle(window, &shell, cx);
    cx.update_window(window.into(), |_, window, cx| window.click(format!("node-{node}"), cx)).unwrap();
    settle(window, &shell, cx);
    cx.update_window(window.into(), |_, window, cx| window.click("tab-files", cx)).unwrap();
    settle(window, &shell, cx);
    let rows: Vec<usize> = cx.update(|cx| shell.read(cx).model().view().files.iter().enumerate().filter(|(_, file)| file.name == "same.txt").map(|(ix, _)| ix).collect());
    assert_eq!(rows.len(), 2);
    // The second is chosen before the first was read: what is shown is the second.
    cx.update_window(window.into(), |_, window, cx| {
        window.click(format!("file-{}", rows[0]), cx);
        window.click(format!("file-{}", rows[1]), cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.update(|cx| match shell.read(cx).shown() {
        Some(Shown::Text { content, plain, .. }) => {
            assert_eq!(content.text, "second");
            assert!(plain);
        }
        _ => panic!("the file is not shown as text"),
    });
}

// The page view's rules that need no engine: what it serves and where it may go.

#[test]
fn a_page_gets_only_the_files_of_its_own_folder() {
    let bench = Bench::new("served");
    let folder = bench.base.join("page");
    std::fs::create_dir_all(folder.join("inner")).unwrap();
    std::fs::write(folder.join("index.html"), "<p>page</p>").unwrap();
    std::fs::write(folder.join("inner/p.png"), "png").unwrap();
    std::fs::write(bench.base.join("secret.txt"), "outside").unwrap();
    let served = |path: &str| worktrail_gpui::page::served(&folder, path);
    assert_eq!(served("/index.html"), Some(folder.join("index.html")));
    assert_eq!(served("/inner/p.png"), Some(folder.join("inner/p.png")));
    assert_eq!(served("/../secret.txt"), None);
    assert_eq!(served("/inner/../../secret.txt"), None);
    assert_eq!(served("/missing.html"), None);
    assert_eq!(served("/inner"), None);
    // A name of the page's own folder that is not plain ASCII is served by its escaped address; an escaped way out
    // is still out.
    std::fs::write(folder.join("σελίδα 1.html"), "<p>greek</p>").unwrap();
    assert_eq!(served(&format!("/{}", worktrail_gpui::page::escaped("σελίδα 1.html"))), Some(folder.join("σελίδα 1.html")));
    assert_eq!(served("/%2E%2E/secret.txt"), None);
    assert_eq!(served("/%2e%2e%2fsecret.txt"), None);
    assert_eq!(served("/%FF%FE.html"), None);
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(bench.base.join("secret.txt"), folder.join("link.txt")).unwrap();
        assert_eq!(served("/link.txt"), None, "a link out of the folder is not followed");
    }
}

#[test]
fn a_page_may_go_nowhere_but_to_its_own_files() {
    use worktrail_gpui::page::{POLICY, may_go, rewritten};
    assert!(may_go("worktrail://localhost/index.html?lang=el"));
    assert!(may_go("about:blank"));
    for address in ["https://example.com/", "http://127.0.0.1:8080/", "file:///etc/passwd", "worktrail://elsewhere/index.html", "javascript:alert(1)", "mailto:a@b.c", "data:text/html,x"] {
        assert!(!may_go(address), "{address}");
    }
    assert!(POLICY.contains("default-src 'none'") && POLICY.contains("connect-src 'none'") && POLICY.contains("webrtc 'block'"));
    assert!(!POLICY.contains("http") && !POLICY.contains('*'));
    // The pages speak to upstream's application by WebKit's name; here they get the bridge's.
    let page = "function send(o){if(window.webkit&&window.webkit.messageHandlers&&window.webkit.messageHandlers.worktree)window.webkit.messageHandlers.worktree.postMessage(o)}";
    assert_eq!(rewritten(page), "function send(o){if(window.worktrailBridge)window.worktrailBridge.postMessage(o)}");
}

// The second slice: sheets, menus, the header's fields, search.

/// Does `act` in the window, then lets the window's work end.
fn step(window: WindowHandle<Root>, shell: &Entity<Shell>, cx: &mut TestAppContext, act: impl FnOnce(&mut gpui_kit::Window, &mut gpui_kit::App)) {
    cx.update_window(window.into(), |_, window, cx| act(window, cx)).unwrap();
    settle(window, shell, cx);
}

fn ask_node(id: &str, what: &'static str) -> Box<dyn gpui_kit::Action> {
    Box::new(NodeDo { id: id.to_string().into(), what: what.into() })
}

fn ask_row(list: &'static str, key: &str, what: &'static str) -> Box<dyn gpui_kit::Action> {
    Box::new(RowDo { row: list.into(), key: key.to_string().into(), what: what.into() })
}

fn titles(bench: &Bench) -> Vec<String> {
    fn walk(items: &serde_json::Value, out: &mut Vec<String>) {
        for item in items.as_array().into_iter().flatten() {
            out.push(item["path"].as_str().unwrap_or_default().to_string());
            walk(&item["children"], out);
        }
    }
    let mut out = Vec::new();
    walk(&bench.run(&["tree", "--json"])["children"], &mut out);
    out
}

#[gpui_kit::test]
fn a_new_node_is_made_from_its_sheet_with_return(cx: &mut TestAppContext) {
    let bench = Bench::new("new-node");
    bench.run(&["init"]);
    let parent = bench.node("/", "Πελάτες", "folder");
    let (window, shell) = open(&bench, cx);
    settle(window, &shell, cx);
    step(window, &shell, cx, |window, cx| window.click(format!("node-{parent}"), cx));
    step(window, &shell, cx, |window, cx| window.click("new-node", cx));
    step(window, &shell, cx, |window, cx| {
        assert_eq!(window.find("form-title").label(), Some("New node in “Πελάτες”"));
        // An empty title does nothing: the sheet stays.
        window.press("enter", cx);
    });
    step(window, &shell, cx, |window, cx| {
        assert!(window.try_find("form-title").is_some());
        assert_eq!(window.find("form-text").focused(), Some(true));
        window.input("Έργο Γάμμα", cx);
        window.click("form-kind-topic", cx);
        window.click("form-text", cx);
        window.press("enter", cx);
    });
    step(window, &shell, cx, |window, _| assert!(window.try_find("form-title").is_none()));
    // One Return, one node: the field and the window both hear it.
    assert_eq!(titles(&bench), ["Πελάτες", "Πελάτες/Έργο Γάμμα"]);
    cx.update(|cx| {
        let view = shell.read(cx).model().view();
        let detail = view.detail.expect("the new node is shown");
        assert_eq!(detail.title, "Έργο Γάμμα");
        assert_eq!(detail.kind.id(), "topic");
    });
}

#[gpui_kit::test]
fn return_in_the_explorer_renames_and_escape_leaves_the_name(cx: &mut TestAppContext) {
    let bench = Bench::new("rename");
    bench.run(&["init"]);
    let node = bench.node("/", "Old", "folder");
    let (window, shell) = open(&bench, cx);
    settle(window, &shell, cx);
    step(window, &shell, cx, |window, cx| window.click(format!("node-{node}"), cx));
    step(window, &shell, cx, |window, cx| window.press("enter", cx));
    step(window, &shell, cx, |window, cx| {
        assert_eq!(window.find("form-title").label(), Some("Rename “Old”"));
        assert_eq!(window.find("form-text").value(), Some("Old"));
        window.press("escape", cx);
    });
    step(window, &shell, cx, |window, _| assert!(window.try_find("form-title").is_none()));
    assert_eq!(titles(&bench), ["Old"]);
    step(window, &shell, cx, |window, cx| window.dispatch_action(ask_node(&node, "rename"), cx));
    step(window, &shell, cx, |window, cx| {
        // A click beside the field leaves the keys in it. The name is selected: what is typed replaces it.
        window.click("form-title", cx);
        window.input("Νέο όνομα", cx);
        window.click("form-yes", cx);
    });
    step(window, &shell, cx, |window, _| assert!(window.try_find("form-title").is_none()));
    assert_eq!(titles(&bench), ["Νέο όνομα"]);
}

#[gpui_kit::test]
fn a_node_is_moved_under_the_node_chosen_in_the_sheet(cx: &mut TestAppContext) {
    let bench = Bench::new("move");
    bench.run(&["init"]);
    let a = bench.node("/", "A", "folder");
    let inside = bench.node(&format!("@{a}"), "Inside", "project");
    let b = bench.node("/", "B", "folder");
    let (window, shell) = open(&bench, cx);
    settle(window, &shell, cx);
    step(window, &shell, cx, |window, cx| window.click(format!("node-{a}"), cx));
    step(window, &shell, cx, |window, cx| window.dispatch_action(ask_node(&a, "move"), cx));
    step(window, &shell, cx, |window, cx| {
        // Not under itself, not under what it holds.
        assert!(window.try_find(format!("form-node-{a}")).is_none());
        assert!(window.try_find(format!("form-node-{inside}")).is_none());
        // Nothing chosen: Move does nothing.
        window.click("form-yes", cx);
    });
    step(window, &shell, cx, |window, cx| {
        assert!(window.try_find("form-title").is_some());
        window.click(format!("form-node-{b}"), cx);
        window.click("form-yes", cx);
    });
    step(window, &shell, cx, |window, _| assert!(window.try_find("form-title").is_none()));
    assert!(titles(&bench).contains(&"B/A/Inside".to_string()));
}

#[gpui_kit::test]
fn the_menu_of_a_node_hides_it_archives_it_and_asks_before_the_trash(cx: &mut TestAppContext) {
    let bench = Bench::new("node-menu");
    bench.run(&["init"]);
    let first = bench.node("/", "First", "folder");
    let second = bench.node("/", "Second", "folder");
    let (window, shell) = open(&bench, cx);
    settle(window, &shell, cx);
    step(window, &shell, cx, |window, cx| window.click(format!("node-{first}"), cx));
    step(window, &shell, cx, |window, cx| window.dispatch_action(ask_node(&second, "up"), cx));
    cx.update(|cx| assert_eq!(shell.read(cx).model().view().roots.iter().map(|node| node.title.clone()).collect::<Vec<_>>(), ["Second", "First"]));
    step(window, &shell, cx, |window, cx| window.dispatch_action(ask_node(&second, "hide"), cx));
    step(window, &shell, cx, |window, _| assert!(window.try_find(format!("node-{second}")).is_none(), "a hidden node is not listed"));
    step(window, &shell, cx, |window, cx| window.click("show-hidden", cx));
    step(window, &shell, cx, |window, cx| {
        assert!(window.try_find(format!("node-{second}")).is_some());
        window.dispatch_action(ask_node(&second, "hide"), cx);
    });
    step(window, &shell, cx, |window, cx| window.dispatch_action(ask_node(&second, "history"), cx));
    cx.update(|cx| assert!(shell.read(cx).model().view().roots.iter().any(|node| node.id == second && node.is_archived())));
    step(window, &shell, cx, |window, cx| window.dispatch_action(ask_node(&first, "trash"), cx));
    step(window, &shell, cx, |window, cx| {
        assert_eq!(window.find("confirmation-title").label(), Some("Move “First” to the trash?"));
        window.press("escape", cx);
    });
    assert!(bench.base.join("tree/First").is_dir());
}

#[gpui_kit::test]
fn the_header_sets_the_kind_the_status_and_the_tags(cx: &mut TestAppContext) {
    let bench = Bench::new("header");
    bench.run(&["init"]);
    let node = bench.node("/", "Case", "project");
    let (window, shell) = open(&bench, cx);
    settle(window, &shell, cx);
    step(window, &shell, cx, |window, cx| window.click(format!("node-{node}"), cx));
    // Each kind of the picker is set by its button.
    for kind in ["folder", "project", "topic"] {
        step(window, &shell, cx, |window, cx| window.click(format!("kind-{kind}"), cx));
        assert_eq!(bench.run(&["node", "show", &format!("@{node}")])["kind"], kind);
    }
    step(window, &shell, cx, |window, cx| {
        window.click("status", cx);
        window.input("σε εξέλιξη", cx);
        window.press("enter", cx);
    });
    step(window, &shell, cx, |window, cx| {
        window.click("tag", cx);
        window.input("δάνεια", cx);
        window.press("enter", cx);
    });
    let shown = bench.run(&["node", "show", &format!("@{node}")]);
    assert_eq!(shown["kind"], "topic");
    assert_eq!(shown["status"], "σε εξέλιξη");
    assert_eq!(shown["tags"], serde_json::json!(["δάνεια"]));
    step(window, &shell, cx, |window, cx| {
        assert_eq!(window.find("tag").value(), Some(""));
        assert_eq!(window.find("status").value(), Some("σε εξέλιξη"));
        window.click(("untag", 0usize), cx);
    });
    assert_eq!(bench.run(&["node", "show", &format!("@{node}")])["tags"], serde_json::json!([]));
}

#[gpui_kit::test]
fn a_search_lists_what_it_found_and_a_click_goes_there(cx: &mut TestAppContext) {
    let bench = Bench::new("search");
    bench.run(&["init"]);
    let node = bench.node("/", "Case", "project");
    bench.node("/", "Other", "project");
    bench.run(&["note", "add", &format!("@{node}"), "Η λέξη μοναδικότητα είναι εδώ"]);
    let other = bench.node("/", "Zeta", "project");
    let (window, shell) = open(&bench, cx);
    settle(window, &shell, cx);
    // With a node selected: the keys typed in the search field are the field's, not the Explorer's.
    step(window, &shell, cx, |window, cx| window.click(format!("node-{other}"), cx));
    step(window, &shell, cx, |window, cx| {
        window.click("search", cx);
        window.input("μοναδικότητα", cx);
        window.press("up", cx);
        window.press("down", cx);
        window.press("enter", cx);
    });
    cx.update(|cx| {
        let view = shell.read(cx).model().view();
        assert_eq!(view.selection.as_deref(), Some(other.as_str()), "an arrow in the field moved the selection");
        assert!(view.sheet.is_none(), "Return in the field opened a sheet");
    });
    step(window, &shell, cx, |window, cx| {
        assert!(window.find("hit-0").label().is_some_and(|label| label.contains("μοναδικότητα")));
        window.click("hit-0", cx);
    });
    step(window, &shell, cx, |window, _| {
        assert!(window.try_find("hit-0").is_none());
        assert_eq!(window.find("node-title").label(), Some("Case"));
    });
}

#[gpui_kit::test]
fn the_menu_of_a_document_notes_it_archives_it_and_asks_before_the_trash(cx: &mut TestAppContext) {
    let bench = Bench::new("row-menu");
    bench.run(&["init"]);
    let node = bench.node("/", "Case", "project");
    let source = bench.base.join("plan.md");
    std::fs::write(&source, "# Plan\n").unwrap();
    bench.run(&["doc", "add", &format!("@{node}"), &source.to_string_lossy()]);
    let (window, shell) = open(&bench, cx);
    settle(window, &shell, cx);
    step(window, &shell, cx, |window, cx| window.click(format!("node-{node}"), cx));
    step(window, &shell, cx, |window, cx| window.click("tab-documents", cx));
    let plan = cx.update(|cx| shell.read(cx).model().view().documents[0].file.clone());
    let plan = plan.as_str();
    // A row that is no longer there: nothing happens, and not to its neighbour.
    step(window, &shell, cx, |window, cx| window.dispatch_action(ask_row("document", "/not/there.md", "trash"), cx));
    cx.update(|cx| assert!(shell.read(cx).model().view().pending_trash.is_none()));
    // A note on it.
    step(window, &shell, cx, |window, cx| window.dispatch_action(ask_row("document", plan, "note"), cx));
    step(window, &shell, cx, |window, cx| {
        assert_eq!(window.find("form-title").label(), Some("Note on “plan.md”"));
        window.input("το τελικό", cx);
        window.press("cmd-enter", cx);
    });
    cx.update(|cx| assert_eq!(shell.read(cx).model().view().documents[0].note.as_deref(), Some("το τελικό")));
    // A note of two lines keeps its lines: Return in its field is a new line, ⌘Return keeps the note.
    let file = cx.update(|cx| shell.read(cx).model().view().documents[0].file.clone());
    let node_path = cx.update(|cx| shell.read(cx).model().view().documents[0].node.clone());
    bench.run(&["annotate", &node_path, &file, "πρώτη γραμμή\nδεύτερη γραμμή"]);
    step(window, &shell, cx, |window, cx| window.click("refresh", cx));
    step(window, &shell, cx, |window, cx| window.dispatch_action(ask_row("document", plan, "note"), cx));
    step(window, &shell, cx, |window, cx| {
        assert_eq!(shell.read(cx).form_text(cx).as_deref(), Some("πρώτη γραμμή\nδεύτερη γραμμή"));
        window.press("enter", cx);
    });
    step(window, &shell, cx, |window, cx| {
        assert!(window.try_find("form-title").is_some(), "Return in a note is a new line");
        window.click("form-no", cx);
    });
    // Unchanged, the note cannot be saved (the Swift app's Save is off): ⌘Return does nothing, Escape closes.
    step(window, &shell, cx, |window, cx| window.dispatch_action(ask_row("document", plan, "note"), cx));
    step(window, &shell, cx, |window, cx| window.press("cmd-enter", cx));
    step(window, &shell, cx, |window, cx| {
        assert!(window.try_find("form-title").is_some());
        window.press("escape", cx);
    });
    step(window, &shell, cx, |window, _| assert!(window.try_find("form-title").is_none()));
    cx.update(|cx| assert_eq!(shell.read(cx).model().view().documents[0].note.as_deref(), Some("πρώτη γραμμή\nδεύτερη γραμμή")));
    step(window, &shell, cx, |window, cx| window.dispatch_action(ask_row("document", plan, "note"), cx));
    step(window, &shell, cx, |window, cx| {
        window.input("το τελικό", cx);
        window.press("cmd-enter", cx);
    });
    // To History and back.
    step(window, &shell, cx, |window, cx| window.dispatch_action(ask_row("document", plan, "history"), cx));
    cx.update(|cx| assert!(shell.read(cx).model().view().documents[0].is_archived()));
    step(window, &shell, cx, |window, cx| window.dispatch_action(ask_row("document", plan, "history"), cx));
    cx.update(|cx| assert!(!shell.read(cx).model().view().documents[0].is_archived()));
    // The trash asks; Escape keeps the document, Return moves it.
    for (key, left) in [("escape", 1), ("enter", 0)] {
        step(window, &shell, cx, |window, cx| window.dispatch_action(ask_row("document", plan, "trash"), cx));
        step(window, &shell, cx, |window, cx| {
            assert_eq!(window.find("confirmation-title").label(), Some("Move “plan.md” to the trash?"));
            window.press(key, cx);
        });
        cx.update(|cx| assert_eq!(shell.read(cx).model().view().documents.len(), left, "{key}"));
    }
    assert!(std::fs::read_dir(bench.base.join("tree/.trash")).unwrap().count() > 0);
    // After the answer the keys are not the Explorer's: Return renames nothing.
    step(window, &shell, cx, |window, cx| window.press("enter", cx));
    cx.update(|cx| assert!(shell.read(cx).model().view().sheet.is_none()));
}

#[gpui_kit::test]
fn a_reference_is_added_from_its_sheet(cx: &mut TestAppContext) {
    let bench = Bench::new("reference");
    bench.run(&["init"]);
    let from = bench.node("/", "From", "project");
    let to = bench.node("/", "To", "project");
    let (window, shell) = open(&bench, cx);
    settle(window, &shell, cx);
    step(window, &shell, cx, |window, cx| window.click(format!("node-{from}"), cx));
    step(window, &shell, cx, |window, cx| window.click("tab-references", cx));
    step(window, &shell, cx, |window, cx| window.click("add-reference", cx));
    step(window, &shell, cx, |window, cx| {
        assert!(window.try_find(format!("form-node-{from}")).is_none(), "not to itself");
        window.click(format!("form-node-{to}"), cx);
        window.click("form-extra", cx);
        window.input("σχετικό", cx);
        window.press("enter", cx);
    });
    let listed = bench.run(&["ref", "list", &format!("@{from}")]);
    assert_eq!(listed["outgoing"].as_array().map(Vec::len), Some(1));
    assert_eq!(listed["outgoing"][0]["to"]["id"], to.as_str());
    assert_eq!(listed["outgoing"][0]["note"], "σχετικό");
    step(window, &shell, cx, |window, _| assert!(window.try_find("form-title").is_none()));
    // And taken away from the row's menu.
    step(window, &shell, cx, |window, cx| window.dispatch_action(ask_row("reference-to", &to, "remove"), cx));
    assert_eq!(bench.run(&["ref", "list", &format!("@{from}")])["outgoing"].as_array().map(Vec::len), Some(0));
}

// The third slice: an email's card, rows by what they are, the keys after a click on the node's side.

#[gpui_kit::test]
fn an_email_shows_its_card_and_the_card_hides_it_and_asks_before_the_trash(cx: &mut TestAppContext) {
    let bench = Bench::new("email");
    bench.run(&["init"]);
    let node = bench.node("/", "Mail", "project");
    bench.run(&["email", "add", &format!("@{node}"), "m1", "--note", "η αρχική προσφορά"]);
    let (window, shell) = open(&bench, cx);
    settle(window, &shell, cx);
    step(window, &shell, cx, |window, cx| window.click(format!("node-{node}"), cx));
    step(window, &shell, cx, |window, cx| window.click("tab-emails", cx));
    step(window, &shell, cx, |window, cx| window.click("email-0", cx));
    cx.run_until_parked();
    step(window, &shell, cx, |window, cx| {
        let card = window.find("email-card").label().unwrap_or_default().to_string();
        assert!(card.contains("From: Άννα") && card.contains("To: Me"), "{card}");
        assert_eq!(window.find("shown-title").label(), Some("Προσφορά: φάση 1"));
        // Return after a click on the node's side renames nothing.
        window.press("enter", cx);
    });
    cx.update(|cx| assert!(shell.read(cx).model().view().sheet.is_none()));
    // An attachment of the card opens in its program (written down here, not opened).
    cx.update(|cx| cx.set_global(worktrail_gpui::shell::DryOpen::default()));
    step(window, &shell, cx, |window, cx| window.click(("email-attachment", 0usize), cx));
    cx.run_until_parked();
    let opened = cx.update(|cx| cx.global::<worktrail_gpui::shell::DryOpen>().0.lock().unwrap().pop());
    assert!(matches!(&opened, Some(worktrail_view::workspace::Open::File(path)) if path.ends_with("offer.pdf")), "{opened:?}");
    // The trash asks; Escape keeps the email.
    step(window, &shell, cx, |window, cx| window.click("email-trash", cx));
    step(window, &shell, cx, |window, cx| {
        assert!(window.try_find("confirmation-title").is_some());
        window.press("escape", cx);
    });
    cx.update(|cx| assert_eq!(shell.read(cx).model().view().emails.len(), 1));
    // Another tab and back: no card stands without its email.
    step(window, &shell, cx, |window, cx| window.click("tab-notes", cx));
    step(window, &shell, cx, |window, cx| window.click("tab-emails", cx));
    step(window, &shell, cx, |window, cx| {
        assert!(window.try_find("email-card").is_none());
        window.click("email-0", cx);
    });
    cx.run_until_parked();
    step(window, &shell, cx, |window, cx| window.click("email-hide", cx));
    assert!(bench.run(&["email", "list", &format!("@{node}")]).to_string().contains("\"hidden\":true"));
}

#[gpui_kit::test]
fn the_menu_of_a_meeting_removes_its_link(cx: &mut TestAppContext) {
    let bench = Bench::new("meeting");
    bench.run(&["init"]);
    let node = bench.node("/", "Case", "project");
    let folder = bench.base.join("meetings/recording-2026-11-10-10-00");
    std::fs::create_dir_all(&folder).unwrap();
    let transcript = folder.join("recording-2026-11-10-10-00.transcript.txt");
    std::fs::write(&transcript, "Speaker 1: we agreed on the budget\n").unwrap();
    std::fs::write(folder.join("recording-2026-11-10-10-00.mic.m4a"), "").unwrap();
    bench.run(&["meeting", "link", &format!("@{node}"), "recording-2026-11-10-10-00"]);
    let (window, shell) = open(&bench, cx);
    settle(window, &shell, cx);
    step(window, &shell, cx, |window, cx| window.click(format!("node-{node}"), cx));
    step(window, &shell, cx, |window, cx| window.click("tab-meetings", cx));
    let key = cx.update(|cx| {
        let meeting = shell.read(cx).model().view().meetings[0].clone();
        format!("{}|{}", meeting.node, meeting.folder)
    });
    step(window, &shell, cx, |window, cx| {
        assert!(window.try_find("meeting-0").is_some());
        window.dispatch_action(ask_row("meeting", &key, "unlink"), cx);
    });
    cx.update(|cx| assert!(shell.read(cx).model().view().meetings.is_empty()));
    assert!(transcript.is_file(), "the recording is not touched");
}

#[gpui_kit::test]
fn one_message_saved_in_a_node_and_in_a_node_under_it_is_hidden_only_where_asked(cx: &mut TestAppContext) {
    let bench = Bench::new("email-twice");
    bench.run(&["init"]);
    let above = bench.node("/", "Above", "project");
    let under = bench.node(&format!("@{above}"), "Under", "topic");
    bench.run(&["email", "add", &format!("@{above}"), "m1"]);
    bench.run(&["email", "add", &format!("@{under}"), "m1"]);
    let (window, shell) = open(&bench, cx);
    settle(window, &shell, cx);
    step(window, &shell, cx, |window, cx| window.click(format!("node-{above}"), cx));
    step(window, &shell, cx, |window, cx| window.click("tab-emails", cx));
    // The node lists its own copy; the row is named by node and key, so the other copy is another row.
    let emails = cx.update(|cx| shell.read(cx).model().view().emails.clone());
    assert_eq!(emails.len(), 1);
    step(window, &shell, cx, |window, cx| window.dispatch_action(ask_row("email", &emails[0].id(), "hide"), cx));
    let hidden = |node: &str| bench.run(&["email", "list", &format!("@{node}")]).to_string().contains("\"hidden\":true");
    assert!(hidden(&above));
    assert!(!hidden(&under), "the copy of the node under it was hidden too");
    // The key alone names no row.
    step(window, &shell, cx, |window, cx| window.dispatch_action(ask_row("email", &emails[0].key, "trash"), cx));
    cx.update(|cx| assert!(shell.read(cx).model().view().pending_trash.is_none()));
}

// The fourth slice: what is done with files and documents.

#[gpui_kit::test]
fn a_file_gets_a_folder_a_new_name_and_the_trash_after_a_question(cx: &mut TestAppContext) {
    let bench = Bench::new("files");
    bench.run(&["init"]);
    let node = bench.node("/", "Case", "project");
    let folder = bench.base.join("tree/Case");
    std::fs::write(folder.join("a.txt"), "one\n").unwrap();
    let (window, shell) = open(&bench, cx);
    settle(window, &shell, cx);
    step(window, &shell, cx, |window, cx| window.click(format!("node-{node}"), cx));
    step(window, &shell, cx, |window, cx| window.click("tab-files", cx));
    // A new folder: an empty name does nothing, Escape closes, Return makes it.
    step(window, &shell, cx, |window, cx| window.click("files-new-folder", cx));
    step(window, &shell, cx, |window, cx| {
        assert_eq!(window.find("form-title").label(), Some("New folder"));
        window.press("enter", cx);
    });
    step(window, &shell, cx, |window, cx| {
        assert!(window.try_find("form-title").is_some());
        window.press("escape", cx);
    });
    step(window, &shell, cx, |window, cx| {
        assert!(window.try_find("form-title").is_none());
        window.click("files-new-folder", cx);
    });
    step(window, &shell, cx, |window, cx| {
        window.input("Υλικό", cx);
        window.press("enter", cx);
    });
    step(window, &shell, cx, |window, _| assert!(window.try_find("form-title").is_none()));
    assert!(folder.join("Υλικό").is_dir());
    // A name that is taken: the form stays and says why, in front; the corrected name is then taken.
    cx.update_window(window.into(), |_, window, cx| window.click("files-new-folder", cx)).unwrap();
    settle(window, &shell, cx);
    let why = refused(window, &shell, cx, |window, cx| {
        window.input("Υλικό", cx);
        window.press("enter", cx);
    });
    cx.update_window(window.into(), |_, window, cx| {
        assert!(window.try_find("form-title").is_some(), "the form closed on a refusal");
        assert_eq!(window.find("form-problem").label(), Some(why.as_str()));
        window.input(" 2", cx);
        window.press("enter", cx);
    })
    .unwrap();
    settle(window, &shell, cx);
    step(window, &shell, cx, |window, _| assert!(window.try_find("form-title").is_none()));
    assert!(folder.join("Υλικό 2").is_dir());
    // A new name.
    let file = cx.update(|cx| shell.read(cx).model().view().files.iter().find(|file| file.name == "a.txt").unwrap().file.clone());
    step(window, &shell, cx, |window, cx| window.dispatch_action(ask_row("file", &file, "rename"), cx));
    step(window, &shell, cx, |window, cx| {
        assert_eq!(window.find("form-title").label(), Some("Rename “a.txt”"));
        window.press("escape", cx);
    });
    assert!(folder.join("a.txt").is_file());
    // Shown, then renamed: the viewer does not keep the file under the name it no longer has.
    step(window, &shell, cx, |window, cx| {
        assert!(window.try_find("form-title").is_none());
        window.dispatch_action(ask_row("file", &file, "rename"), cx);
    });
    step(window, &shell, cx, |window, cx| {
        assert_eq!(window.find("form-text").value(), Some("a.txt"));
        window.input("β.txt", cx);
        window.press("enter", cx);
    });
    step(window, &shell, cx, |window, _| assert!(window.try_find("form-title").is_none()));
    assert!(folder.join("β.txt").is_file() && !folder.join("a.txt").exists());
    // The trash asks: Escape keeps the file, Return moves it.
    let file = cx.update(|cx| shell.read(cx).model().view().files.iter().find(|file| file.name == "β.txt").unwrap().file.clone());
    for (key, there) in [("escape", true), ("enter", false)] {
        step(window, &shell, cx, |window, cx| window.dispatch_action(ask_row("file", &file, "trash"), cx));
        step(window, &shell, cx, |window, cx| {
            assert_eq!(window.find("confirmation-title").label(), Some("Move “β.txt” to the trash?"));
            window.press(key, cx);
        });
        step(window, &shell, cx, |window, _| assert!(window.try_find("confirmation-title").is_none()));
        assert_eq!(folder.join("β.txt").exists(), there, "{key}");
    }
    assert!(std::fs::read_dir(bench.base.join("tree/.trash")).unwrap().count() > 0);
}

#[gpui_kit::test]
fn documents_are_made_named_put_in_history_and_their_folders_made_and_removed(cx: &mut TestAppContext) {
    let bench = Bench::new("documents");
    bench.run(&["init"]);
    let node = bench.node("/", "Case", "project");
    let (window, shell) = open(&bench, cx);
    settle(window, &shell, cx);
    step(window, &shell, cx, |window, cx| window.click(format!("node-{node}"), cx));
    step(window, &shell, cx, |window, cx| window.click("tab-documents", cx));
    // An empty Word document.
    step(window, &shell, cx, |window, cx| window.dispatch_action(ask_row("bar", "", "new-word"), cx));
    step(window, &shell, cx, |window, cx| {
        assert_eq!(window.find("form-title").label(), Some("New Word document"));
        // Typed with its extension: it does not get it twice.
        window.input("Πρόταση.docx", cx);
        window.press("enter", cx);
    });
    let names = |cx: &mut TestAppContext| cx.update(|cx| shell.read(cx).model().view().documents.iter().map(|document| document.name.clone()).collect::<Vec<_>>());
    assert_eq!(names(cx), ["Πρόταση.docx"]);
    // Its name; the extension stays.
    let file = cx.update(|cx| shell.read(cx).model().view().documents[0].file.clone());
    step(window, &shell, cx, |window, cx| window.dispatch_action(ask_row("document", &file, "rename"), cx));
    step(window, &shell, cx, |window, cx| {
        assert_eq!(window.find("form-text").value(), Some("Πρόταση"));
        window.input("Προσφορά", cx);
        window.press("enter", cx);
    });
    assert_eq!(names(cx), ["Προσφορά.docx"]);
    // A folder of documents: made, renamed, removed after a question.
    step(window, &shell, cx, |window, cx| window.dispatch_action(ask_row("bar", "", "new-folder"), cx));
    step(window, &shell, cx, |window, cx| {
        window.input("Συμβάσεις", cx);
        window.press("enter", cx);
    });
    step(window, &shell, cx, |window, cx| {
        assert!(window.find("folder-0").label().is_some_and(|label| label.contains("Συμβάσεις")));
        window.dispatch_action(ask_row("folder", "Συμβάσεις", "rename"), cx);
    });
    step(window, &shell, cx, |window, cx| {
        assert_eq!(window.find("form-title").label(), Some("Rename the folder “Συμβάσεις”"));
        window.input("Τελικά", cx);
        window.press("enter", cx);
    });
    cx.update(|cx| assert_eq!(shell.read(cx).model().view().document_folders.iter().map(|folder| folder.path.clone()).collect::<Vec<_>>(), ["Τελικά"]));
    for (key, left) in [("escape", 1), ("enter", 0)] {
        step(window, &shell, cx, |window, cx| window.dispatch_action(ask_row("folder", "Τελικά", "remove"), cx));
        step(window, &shell, cx, |window, cx| {
            assert_eq!(window.find("confirmation-title").label(), Some("Remove the folder “Τελικά”?"));
            window.press(key, cx);
        });
        cx.update(|cx| assert_eq!(shell.read(cx).model().view().document_folders.len(), left, "{key}"));
    }
    // History: the document leaves the list and is found under its History row.
    let file = cx.update(|cx| shell.read(cx).model().view().documents[0].file.clone());
    step(window, &shell, cx, |window, cx| window.dispatch_action(ask_row("document", &file, "history"), cx));
    step(window, &shell, cx, |window, cx| {
        assert!(window.try_find("document-0").is_none());
        assert_eq!(window.find("documents-history").label(), Some("History (1)"));
        window.click("documents-history", cx);
    });
    step(window, &shell, cx, |window, _| assert!(window.try_find("document-0").is_some()));
}

// The fifth slice: the hot keys and their page of Settings.

use worktrail_gpui::keys::{self, Keys};
use worktrail_gpui::settings::Settings;
use worktrail_view::models::{FileRole, SavedAttachment};
use worktrail_view::sheets::{ActiveSheet, DetailTab};
use worktrail_view::shortcuts::ShortcutAction;

/// The key an operation has now, as the window is given it.
fn key_of(action: ShortcutAction, cx: &mut TestAppContext) -> String {
    cx.update(|cx| keys::stroke(&cx.global::<Keys>().map.shortcut(action).expect("the operation has a key")))
}

#[gpui_kit::test]
fn the_operations_answer_to_their_hot_keys(cx: &mut TestAppContext) {
    let bench = Bench::new("hot-keys");
    bench.run(&["init"]);
    let node = bench.node("/", "Case", "project");
    let (window, shell) = open(&bench, cx);
    settle(window, &shell, cx);
    step(window, &shell, cx, |window, cx| window.click(format!("node-{node}"), cx));
    let documents = key_of(ShortcutAction::Documents, cx);
    step(window, &shell, cx, |window, cx| window.press(&documents, cx));
    cx.update(|cx| assert_eq!(shell.read(cx).model().view().tab, DetailTab::Documents));
    let search = key_of(ShortcutAction::Search, cx);
    step(window, &shell, cx, |window, cx| window.press(&search, cx));
    step(window, &shell, cx, |window, _| assert_eq!(window.find("search").focused(), Some(true)));
    let rename = key_of(ShortcutAction::Rename, cx);
    step(window, &shell, cx, |window, cx| window.press(&rename, cx));
    step(window, &shell, cx, |window, cx| {
        assert_eq!(window.find("form-title").label(), Some("Rename “Case”"));
        // While a sheet is in front the operations' keys do nothing.
        window.press(&documents, cx);
        window.press("escape", cx);
    });
    // The keys are back in the search field, where ⌘⌫ is the field's own; from the Explorer it is the operation's.
    let trash = key_of(ShortcutAction::MoveToTrash, cx);
    step(window, &shell, cx, |window, cx| window.press(&trash, cx));
    step(window, &shell, cx, |window, cx| {
        assert!(window.try_find("confirmation-title").is_none());
        window.click(format!("node-{node}"), cx);
    });
    step(window, &shell, cx, |window, cx| window.press(&trash, cx));
    step(window, &shell, cx, |window, cx| {
        assert!(window.try_find("confirmation-title").is_some());
        window.press("escape", cx);
    });
    assert!(bench.base.join("tree/Case").is_dir());
}

#[gpui_kit::test]
fn a_hot_key_is_changed_on_its_page_kept_and_refused_when_taken(cx: &mut TestAppContext) {
    let bench = Bench::new("hot-keys-page");
    bench.run(&["init"]);
    let node = bench.node("/", "Case", "project");
    let (window, shell) = open(&bench, cx);
    settle(window, &shell, cx);
    step(window, &shell, cx, |window, cx| window.click(format!("node-{node}"), cx));
    let before = key_of(ShortcutAction::Rename, cx);
    // Tall, so that every row is in view.
    let page = cx.open_window(size(px(820.), px(2600.)), |window, cx| {
        let view = cx.new(|cx| Settings::new(window, cx));
        Root::new(view, window, cx)
    });
    let on_page = |cx: &mut TestAppContext, act: &mut dyn FnMut(&mut gpui_kit::Window, &mut gpui_kit::App)| {
        cx.update_window(page.into(), |_, window, cx| {
            act(window, cx);
            window.render_frame(cx);
        })
        .unwrap()
    };
    let rename = ShortcutAction::Rename.id();
    let refresh = ShortcutAction::Refresh.id();
    let custom = |cx: &mut TestAppContext| cx.update(|cx| cx.global::<Keys>().map.custom().clone());
    // Escape alone gives up; nothing changes.
    on_page(cx, &mut |window, cx| window.click(format!("key-{rename}"), cx));
    on_page(cx, &mut |window, cx| {
        assert!(window.find(format!("keys-row-{rename}")).label().is_some_and(|label| label.ends_with("Press keys…")));
        window.press("escape", cx);
    });
    assert!(custom(cx).is_empty());
    // A key without ⌘ or ⌃ is refused, and so is one another operation has.
    on_page(cx, &mut |window, cx| window.click(format!("key-{rename}"), cx));
    on_page(cx, &mut |window, cx| window.press("y", cx));
    on_page(cx, &mut |window, _| assert!(window.find("keys-problem").label().is_some_and(|why| why.contains("has no ⌘ or ⌃"))));
    let search = key_of(ShortcutAction::Search, cx);
    on_page(cx, &mut |window, cx| window.click(format!("key-{refresh}"), cx));
    on_page(cx, &mut |window, cx| window.press(&search, cx));
    on_page(cx, &mut |window, _| assert!(window.find("keys-problem").label().is_some_and(|why| why.contains("already used by"))));
    assert!(custom(cx).is_empty());
    // A free key is taken, kept in the preferences, and acts in the main window; the old key no longer does.
    on_page(cx, &mut |window, cx| window.click(format!("key-{rename}"), cx));
    on_page(cx, &mut |window, cx| window.press("ctrl-alt-j", cx));
    on_page(cx, &mut |window, _| {
        assert_eq!(window.try_find("keys-problem").and_then(|problem| problem.label().map(str::to_string)), None);
        assert!(window.find(format!("keys-row-{rename}")).label().is_some_and(|label| label.ends_with(": ⌃⌥J")));
    });
    assert_eq!(custom(cx).get(ShortcutAction::Rename.raw_value()).map(String::as_str), Some("control+option+j"));
    let kept = std::fs::read_to_string(start::preferences_file(&bench.base.join("home").to_string_lossy())).unwrap();
    assert!(kept.contains("shortcuts.custom") && kept.contains("control+option+j"), "{kept}");
    step(window, &shell, cx, |window, cx| window.press(&before, cx));
    cx.update(|cx| assert!(shell.read(cx).model().view().sheet.is_none(), "the key that was taken away still renames"));
    step(window, &shell, cx, |window, cx| window.press("ctrl-alt-j", cx));
    cx.update(|cx| assert!(matches!(shell.read(cx).model().view().sheet, Some(ActiveSheet::Rename(_)))));
    step(window, &shell, cx, |window, cx| window.press("escape", cx));
    // No key at all, then the default again.
    on_page(cx, &mut |window, cx| window.click(format!("clear-{rename}"), cx));
    assert_eq!(custom(cx).get(ShortcutAction::Rename.raw_value()).map(String::as_str), Some("none"));
    step(window, &shell, cx, |window, cx| window.press("ctrl-alt-j", cx));
    cx.update(|cx| assert!(shell.read(cx).model().view().sheet.is_none()));
    on_page(cx, &mut |window, cx| window.click(format!("default-{rename}"), cx));
    assert!(custom(cx).is_empty());
    step(window, &shell, cx, |window, cx| window.press(&before, cx));
    cx.update(|cx| assert!(matches!(shell.read(cx).model().view().sheet, Some(ActiveSheet::Rename(_)))));
    step(window, &shell, cx, |window, cx| window.press("escape", cx));
    // All back to the defaults: nothing is kept.
    on_page(cx, &mut |window, cx| window.click(format!("key-{refresh}"), cx));
    on_page(cx, &mut |window, cx| window.press("ctrl-alt-u", cx));
    assert_eq!(custom(cx).len(), 1);
    on_page(cx, &mut |window, cx| window.click("restore-all", cx));
    assert!(custom(cx).is_empty());
    let kept = std::fs::read_to_string(start::preferences_file(&bench.base.join("home").to_string_lossy())).unwrap();
    assert!(!kept.contains("shortcuts.custom"), "{kept}");
    // The other pages say they are not there yet.
    // Every page is built: none says it is not there yet.
    on_page(cx, &mut |window, cx| window.click("settings-models", cx));
    on_page(cx, &mut |window, _| assert!(window.try_find("settings-not-yet").is_none()));
}

// The sixth slice: the General page of Settings.

#[gpui_kit::test]
fn the_general_page_saves_a_setting_keeps_a_secret_unseen_and_asks_about_a_synced_folder(cx: &mut TestAppContext) {
    let bench = Bench::new("general");
    bench.run(&["init"]);
    let (window, shell) = open(&bench, cx);
    settle(window, &shell, cx);
    let page = cx.open_window(size(px(820.), px(3200.)), |window, cx| {
        let view = cx.new(|cx| Settings::new(window, cx));
        Root::new(view, window, cx)
    });
    // What is done on the page ends away from the window's thread: wait for it, then draw.
    let on_page = |cx: &mut TestAppContext, act: &mut dyn FnMut(&mut gpui_kit::Window, &mut gpui_kit::App)| {
        cx.update_window(page.into(), |_, window, cx| act(window, cx)).unwrap();
        cx.run_until_parked();
        cx.update_window(page.into(), |_, window, cx| window.render_frame(cx)).unwrap();
    };
    let env = bench.base.join("home/.tool-agents/worktrail/.env");
    let kept = || std::fs::read_to_string(&env).unwrap_or_default();
    on_page(cx, &mut |window, cx| window.click("settings-general", cx));
    on_page(cx, &mut |window, cx| {
        // The tree's folder comes from the bench's environment; the settings of other pages are not here.
        assert_eq!(window.find("row-WORKTRAIL_ROOT").label(), Some("WORKTRAIL_ROOT: set (shell)"));
        assert!(window.try_find("unset-WORKTRAIL_ROOT").is_none());
        assert_eq!(window.find("row-WORKTRAIL_CLAUDE_MODEL").label(), Some("WORKTRAIL_CLAUDE_MODEL: not set"));
        assert!(window.try_find("row-WORKTRAIL_AGENT_LLM_PROVIDER").is_none());
        // Opening the page ran no program: the mail command is asked only by the check's button.
        assert!(!bench.base.join("mail/calls.log").exists());
        window.click("check-settings", cx);
    });
    on_page(cx, &mut |window, cx| {
        assert!(std::fs::read_to_string(bench.base.join("mail/calls.log")).unwrap_or_default().contains("auth status"));
        // An empty value is not saved.
        window.click("save-WORKTRAIL_CLAUDE_MODEL", cx);
    });
    on_page(cx, &mut |window, cx| {
        assert!(window.find("general-problem").label().is_some_and(|why| why.contains("WORKTRAIL_CLAUDE_MODEL")));
        window.click("setting-WORKTRAIL_CLAUDE_MODEL", cx);
        window.input("claude-opus-5-5", cx);
        window.press("enter", cx);
    });
    on_page(cx, &mut |window, _| {
        assert!(window.try_find("general-problem").is_none());
        assert_eq!(window.find("row-WORKTRAIL_CLAUDE_MODEL").label(), Some("WORKTRAIL_CLAUDE_MODEL: set (tool file)"));
        assert_eq!(window.find("setting-WORKTRAIL_CLAUDE_MODEL").value(), Some("claude-opus-5-5"));
        // Each row's state as an icon: set, not set; a problem after the check (the bench's meetings folder is fine).
        assert_eq!(window.find("state-WORKTRAIL_CLAUDE_MODEL").label(), Some("set"));
        assert_eq!(window.find("state-WORKTRAIL_GHOSTTY_APP").label(), Some("not set"));
        // Every setting of the page has its row: the same row, tested above on one of them.
        for key in ["MEETINGS_DIR", "STUDIO_COMMAND", "MAIL_COMMAND", "CLAUDE_COMMAND", "CMUX_COMMAND", "GHOSTTY_APP", "HERDR_COMMAND", "APP_NODE", "APP_CLI", "APP_AGENT"] {
            assert!(window.try_find(format!("row-WORKTRAIL_{key}")).is_some(), "{key}");
        }
    });
    assert!(kept().contains("WORKTRAIL_CLAUDE_MODEL=claude-opus-5-5"));
    // Where Claude Code opens is picked, not typed: saved when chosen, taken away by "Not set".
    on_page(cx, &mut |window, cx| {
        assert!(window.try_find("setting-WORKTRAIL_CLAUDE_TERMINAL").is_none());
        window.click("terminal-ghostty", cx);
    });
    assert!(kept().contains("WORKTRAIL_CLAUDE_TERMINAL=ghostty"));
    on_page(cx, &mut |window, cx| {
        assert_eq!(window.find("row-WORKTRAIL_CLAUDE_TERMINAL").label(), Some("WORKTRAIL_CLAUDE_TERMINAL: set (tool file)"));
        window.click("terminal-none", cx);
    });
    assert!(!kept().contains("WORKTRAIL_CLAUDE_TERMINAL"));
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(std::fs::metadata(&env).unwrap().permissions().mode() & 0o777, 0o600);
    }
    // A secret is kept and never shown again.
    on_page(cx, &mut |window, cx| {
        // What is written in another field and not saved stays there through this save.
        window.click("setting-WORKTRAIL_STUDIO_COMMAND", cx);
        window.input("/not/saved/yet", cx);
        window.click("setting-TAVILY_API_KEY", cx);
        window.input("tvly-not-a-real-key", cx);
        window.click("save-TAVILY_API_KEY", cx);
    });
    on_page(cx, &mut |window, _| {
        assert!(window.find("row-TAVILY_API_KEY").label().is_some_and(|label| label.starts_with("TAVILY_API_KEY: set")));
        // The field is empty again, and a masked field gives its text to nothing that reads the window.
        assert!(matches!(window.find("setting-TAVILY_API_KEY").value(), None | Some("")));
        assert_eq!(window.find("setting-WORKTRAIL_STUDIO_COMMAND").value(), Some("/not/saved/yet"));
    });
    assert!(kept().contains("tvly-not-a-real-key"));
    // A path is chosen in an open panel ("Choose…", a folder or a program by the setting's name); what is chosen is
    // saved as if typed.
    let chosen = bench.base.join("home/meetings-chosen");
    std::fs::create_dir_all(&chosen).unwrap();
    let chosen = chosen.to_string_lossy().into_owned();
    on_page(cx, &mut |window, cx| {
        assert_eq!(window.find("choose-WORKTRAIL_MEETINGS_DIR").label(), Some("Choose…"));
        assert!(window.try_find("choose-WORKTRAIL_CLAUDE_MODEL").is_none());
        let view = window.root::<Root>().flatten().unwrap().read(cx).view().clone().downcast::<Settings>().unwrap();
        view.update(cx, |settings, cx| settings.chosen("WORKTRAIL_MEETINGS_DIR", &chosen, window, cx));
    });
    on_page(cx, &mut |_, _| {});
    assert!(kept().contains(&format!("WORKTRAIL_MEETINGS_DIR={}", bench.base.join("home/meetings-chosen").display())), "{}", kept());
    // Taken away again.
    on_page(cx, &mut |window, cx| window.click("unset-WORKTRAIL_CLAUDE_MODEL", cx));
    on_page(cx, &mut |window, _| assert_eq!(window.find("row-WORKTRAIL_CLAUDE_MODEL").label(), Some("WORKTRAIL_CLAUDE_MODEL: not set")));
    assert!(!kept().contains("WORKTRAIL_CLAUDE_MODEL"));
    // A tree folder a cloud service syncs waits for a yes: Escape writes nothing, Return saves it.
    let synced = bench.base.join("home/Library/CloudStorage/OneDrive-Work/tree");
    std::fs::create_dir_all(&synced).unwrap();
    let synced = synced.to_string_lossy().into_owned();
    for (key, saved) in [("escape", false), ("enter", true)] {
        let path = synced.clone();
        on_page(cx, &mut |window, cx| {
            window.click("setting-WORKTRAIL_ROOT", cx);
            window.press("cmd-a", cx);
            window.input(&path, cx);
            window.click("save-WORKTRAIL_ROOT", cx);
        });
        on_page(cx, &mut |window, cx| {
            assert_eq!(window.find("synced-question").label(), Some("This folder is synced by OneDrive"));
            assert!(!kept().contains("WORKTRAIL_ROOT"), "saved before the answer");
            window.press(key, cx);
        });
        on_page(cx, &mut |window, _| assert!(window.try_find("synced-question").is_none()));
        assert_eq!(kept().contains(&format!("WORKTRAIL_ROOT={synced}")), saved, "{key}");
    }
    // What the tool's file holds is above the shell's value: the saved folder is the one in use, in the window too.
    on_page(cx, &mut |window, _| assert_eq!(window.find("row-WORKTRAIL_ROOT").label(), Some("WORKTRAIL_ROOT: set (tool file)")));
    settle(window, &shell, cx);
    let shown = shell.read_with(cx, |shell, _| shell.model().view().root_path.clone());
    assert!(shown.ends_with("CloudStorage/OneDrive-Work/tree"), "the window shows {shown}");
}

// The seventh slice: the Prompts page of Settings.

#[gpui_kit::test]
fn the_prompts_page_adds_changes_switches_and_removes_a_prompt(cx: &mut TestAppContext) {
    let bench = Bench::new("prompts");
    bench.run(&["init"]);
    let (window, shell) = open(&bench, cx);
    settle(window, &shell, cx);
    let mut view = None;
    let page = cx.open_window(size(px(820.), px(2400.)), |window, cx| {
        let made = cx.new(|cx| Settings::new(window, cx));
        view = Some(made.clone());
        Root::new(made, window, cx)
    });
    let view = view.unwrap();
    let on_page = |cx: &mut TestAppContext, act: &mut dyn FnMut(&mut gpui_kit::Window, &mut gpui_kit::App)| {
        cx.update_window(page.into(), |_, window, cx| act(window, cx)).unwrap();
        cx.run_until_parked();
        cx.update_window(page.into(), |_, window, cx| window.render_frame(cx)).unwrap();
    };
    let listed = || bench.run(&["prompt", "list", "--app"])["prompts"].as_array().unwrap().clone();
    let own = || listed().into_iter().filter(|prompt| prompt["own"] == true).collect::<Vec<_>>();
    on_page(cx, &mut |window, cx| window.click("settings-prompts", cx));
    on_page(cx, &mut |window, cx| {
        assert!(window.try_find("prompts-none").is_some());
        assert_eq!(window.find("prompt-row-no-activity").label(), Some("Which cases have had no activity lately? · no-activity · in use"));
        window.click("prompts-new", cx);
    });
    // Without a text nothing is saved, and the form says why.
    on_page(cx, &mut |window, cx| {
        assert_eq!(window.find("prompt-form").label(), Some("New prompt"));
        assert_eq!(window.find("prompt-title").focused(), Some(true));
        window.input("Σύνοψη εβδομάδας", cx);
        // Switching a prompt of the list off and on leaves the form and what is written in it.
        window.click("prompt-use-no-activity", cx);
    });
    on_page(cx, &mut |window, cx| {
        assert_eq!(window.find("prompt-row-no-activity").label(), Some("Which cases have had no activity lately? · no-activity · off"));
        assert_eq!(window.find("prompt-title").value(), Some("Σύνοψη εβδομάδας"));
        window.click("prompt-use-no-activity", cx);
    });
    on_page(cx, &mut |window, cx| {
        assert_eq!(window.find("prompt-title").value(), Some("Σύνοψη εβδομάδας"));
        window.click("prompt-name", cx);
        window.input("weekly", cx);
        window.press("enter", cx);
    });
    on_page(cx, &mut |window, cx| {
        assert!(window.find("prompt-problem").label().is_some_and(|why| why.contains("a text")));
        assert!(own().is_empty());
        // Several lines; shown in projects only; ⌘Return saves.
        window.click("prompt-text", cx);
        window.input("Τι έγινε αυτή την εβδομάδα;", cx);
        window.press("enter", cx);
        window.input("Με ημερομηνίες.", cx);
        window.click("prompt-in-collections", cx);
        // A name the tool refuses: said in the form, which stays with its text.
        window.click("prompt-name", cx);
        window.input(" summary", cx);
        window.click("prompt-save", cx);
    });
    on_page(cx, &mut |window, cx| {
        assert!(window.find("prompt-problem").label().is_some_and(|why| why.contains("one word")));
        assert!(window.try_find("prompts-problem").is_none());
        window.click("prompt-name", cx);
        window.press("cmd-a", cx);
        window.input("weekly", cx);
        // ⌘Return with the cursor in a one-line field saves once.
        window.click("prompt-title", cx);
    });
    assert_eq!(view.read_with(cx, |view, cx| view.prompts().unwrap().read(cx).form_text(cx)), Some("Τι έγινε αυτή την εβδομάδα;\nΜε ημερομηνίες.".to_string()));
    on_page(cx, &mut |window, cx| window.press("cmd-enter", cx));
    on_page(cx, &mut |window, cx| {
        assert!(window.try_find("prompt-form").is_none());
        assert!(window.try_find("prompts-problem").is_none());
        assert_eq!(window.find("prompt-row-weekly").label(), Some("Σύνοψη εβδομάδας · weekly · in projects only"));
        window.click("prompt-edit-weekly", cx);
    });
    let kept = own();
    assert_eq!((kept.len(), kept[0]["text"].as_str(), kept[0]["show"].to_string()), (1, Some("Τι έγινε αυτή την εβδομάδα;\nΜε ημερομηνίες."), r#"["project"]"#.to_string()));
    // A change of the title alone, under the same name.
    on_page(cx, &mut |window, cx| {
        window.click("prompt-title", cx);
        window.press("cmd-a", cx);
        window.input("Η εβδομάδα", cx);
        window.press("enter", cx);
    });
    on_page(cx, &mut |window, cx| {
        assert!(window.try_find("prompt-form").is_none());
        assert_eq!(window.find("prompt-row-weekly").label(), Some("Η εβδομάδα · weekly · in projects only"));
        window.click("prompt-edit-weekly", cx);
    });
    // A change: another name and shown nowhere; Escape on a second try changes nothing.
    on_page(cx, &mut |window, cx| {
        assert_eq!(window.find("prompt-form").label(), Some("Change the prompt"));
        assert_eq!(window.find("prompt-name").value(), Some("weekly"));
        window.click("prompt-name", cx);
        window.press("cmd-a", cx);
        window.input("week", cx);
        window.click("prompt-in-projects", cx);
        window.click("prompt-save", cx);
    });
    on_page(cx, &mut |window, cx| {
        assert_eq!(window.find("prompt-row-week").label(), Some("Η εβδομάδα · week · shown nowhere"));
        window.click("prompt-edit-week", cx);
    });
    on_page(cx, &mut |window, cx| {
        window.input("άλλο", cx);
        window.press("escape", cx);
    });
    on_page(cx, &mut |window, cx| {
        assert!(window.try_find("prompt-form").is_none());
        // A built-in one is switched off for the application and on again.
        window.click("prompt-use-no-activity", cx);
    });
    assert_eq!(own()[0]["title"], "Η εβδομάδα");
    on_page(cx, &mut |window, cx| {
        assert_eq!(window.find("prompt-row-no-activity").label(), Some("Which cases have had no activity lately? · no-activity · off"));
        window.click("prompt-use-no-activity", cx);
    });
    assert!(listed().iter().all(|prompt| prompt["off"] == false));
    // Removing asks: Escape keeps it, Return removes it.
    for (key, left) in [("escape", 1), ("enter", 0)] {
        on_page(cx, &mut |window, cx| window.click("prompt-remove-week", cx));
        on_page(cx, &mut |window, cx| {
            assert_eq!(window.find("prompt-remove-question").label(), Some("Remove the prompt “Η εβδομάδα”?"));
            window.press(key, cx);
        });
        on_page(cx, &mut |window, _| assert!(window.try_find("prompt-remove-question").is_none()));
        assert_eq!(own().len(), left, "{key}");
    }
}

// The eighth slice: the settings of a project and of a project collection (their prompts).

#[gpui_kit::test]
fn the_settings_of_a_node_hold_its_prompts_and_keep_return_and_escape_for_what_is_open(cx: &mut TestAppContext) {
    let bench = Bench::new("node-settings");
    bench.run(&["init"]);
    let collection = bench.node("", "Πελάτες", "folder");
    let project = bench.node("Πελάτες", "Έργο", "project");
    let (window, shell) = open(&bench, cx);
    settle(window, &shell, cx);
    // What the editor does ends away from the window's thread: wait for it, then draw.
    let go = |cx: &mut TestAppContext, act: &mut dyn FnMut(&mut gpui_kit::Window, &mut gpui_kit::App)| {
        cx.update_window(window.into(), |_, window, cx| act(window, cx)).unwrap();
        cx.run_until_parked();
        settle(window, &shell, cx);
    };
    let own = |node: &str| bench.run(&["prompt", "list", node])["prompts"].as_array().unwrap().iter().filter(|prompt| prompt["own"] == true).count();
    // Straight after the sheet opens, with nothing clicked in it, Escape and Return close it.
    for key in ["escape", "enter"] {
        go(cx, &mut |window, cx| window.dispatch_action(ask_node(&project, "settings"), cx));
        go(cx, &mut |window, cx| {
            assert!(window.try_find("form-title").is_some());
            window.press(key, cx);
        });
        go(cx, &mut |window, _| assert!(window.try_find("form-title").is_none(), "{key} did not close the sheet"));
    }
    go(cx, &mut |window, cx| window.dispatch_action(ask_node(&project, "settings"), cx));
    // The editor is made when the sheet is drawn and reads its prompts after that.
    go(cx, &mut |_, _| {});
    go(cx, &mut |window, cx| {
        assert_eq!(window.find("form-title").label(), Some("Project Settings: “Έργο”"));
        assert!(window.try_find("form-no").is_none());
        assert_eq!(window.try_find("prompts-problem").and_then(|line| line.label().map(str::to_string)), None);
        assert!(window.try_find("prompts-none").is_some());
        window.click("prompts-new", cx);
    });
    // A project's prompt is its own: the form does not ask where it is shown. Escape gives up the form only.
    go(cx, &mut |window, cx| {
        assert!(window.try_find("prompt-form").is_some());
        assert!(window.try_find("prompt-in-collections").is_none());
        window.press("escape", cx);
    });
    go(cx, &mut |window, cx| {
        assert!(window.try_find("prompt-form").is_none());
        assert!(window.try_find("form-title").is_some(), "Escape closed the sheet with the form");
        window.click("prompts-new", cx);
    });
    go(cx, &mut |window, cx| {
        window.input("Τι εκκρεμεί", cx);
        window.click("prompt-name", cx);
        window.input("pending", cx);
        window.click("prompt-text", cx);
        window.input("Τι εκκρεμεί εδώ;", cx);
        // Return in a one-line field saves the prompt, once, and the sheet stays.
        window.click("prompt-name", cx);
        window.press("enter", cx);
    });
    go(cx, &mut |window, cx| {
        assert!(window.try_find("prompt-form").is_none());
        assert!(window.try_find("prompts-problem").is_none());
        assert!(window.try_find("form-title").is_some(), "Return closed the sheet with the form");
        assert!(window.find("prompt-row-pending").label().is_some_and(|label| label.starts_with("Τι εκκρεμεί · pending")));
        window.click("prompt-remove-pending", cx);
    });
    assert_eq!((own("Πελάτες/Έργο"), own("Πελάτες"), own("--app")), (1, 0, 0));
    // Return answers the question about removing, not the sheet.
    go(cx, &mut |window, cx| {
        assert!(window.try_find("prompt-remove-question").is_some());
        window.press("enter", cx);
    });
    go(cx, &mut |window, cx| {
        assert!(window.try_find("prompt-remove-question").is_none());
        assert!(window.try_find("form-title").is_some(), "Return closed the sheet with the question");
        // With nothing open in it, Return is the sheet's "Done".
        window.press("enter", cx);
    });
    assert_eq!(own("Πελάτες/Έργο"), 0);
    go(cx, &mut |window, cx| {
        assert!(window.try_find("form-title").is_none());
        // The hot key opens the settings of the selected node: a project collection's prompts say where they show.
        window.click(gpui_kit::SharedString::from(format!("node-{collection}")), cx);
    });
    let key = key_of(ShortcutAction::ProjectSettings, cx);
    go(cx, &mut |window, cx| window.press(&key, cx));
    go(cx, &mut |window, cx| {
        assert_eq!(window.find("form-title").label(), Some("Project Collection Settings: “Πελάτες”"));
        window.click("prompts-new", cx);
    });
    go(cx, &mut |window, cx| {
        assert!(window.try_find("prompt-in-collections").is_some());
        window.press("escape", cx);
    });
    go(cx, &mut |window, cx| window.press("escape", cx));
    go(cx, &mut |window, _| assert!(window.try_find("form-title").is_none()));
}

// The ninth slice: the Tools page of Settings, against a stand-in for the assistant's program.

fn settings_window(cx: &mut TestAppContext) -> WindowHandle<Root> {
    cx.open_window(size(px(820.), px(1400.)), |window, cx| {
        let view = cx.new(|cx| Settings::new(window, cx));
        Root::new(view, window, cx)
    })
}

#[gpui_kit::test]
fn the_tools_page_says_why_the_tools_cannot_be_listed(cx: &mut TestAppContext) {
    let bench = Bench::new("tools-none");
    bench.run(&["init"]);
    let (window, shell) = open(&bench, cx);
    settle(window, &shell, cx);
    let page = settings_window(cx);
    let on_page = |cx: &mut TestAppContext, act: &mut dyn FnMut(&mut gpui_kit::Window, &mut gpui_kit::App)| {
        cx.update_window(page.into(), |_, window, cx| act(window, cx)).unwrap();
        cx.run_until_parked();
        cx.update_window(page.into(), |_, window, cx| window.render_frame(cx)).unwrap();
    };
    on_page(cx, &mut |window, cx| window.click("settings-tools", cx));
    on_page(cx, &mut |window, cx| {
        assert!(window.find("tools-problem").label().is_some_and(|why| why.contains("WORKTRAIL_APP_AGENT")));
        assert!(window.try_find("tools-save").is_none());
        window.click("tools-again", cx);
    });
    on_page(cx, &mut |window, _| assert!(window.try_find("tools-problem").is_some()));
}

#[gpui_kit::test]
fn the_tools_page_switches_tools_and_saves_only_on_save(cx: &mut TestAppContext) {
    let mut bench = Bench::new("tools");
    let node = String::from_utf8(std::process::Command::new("which").arg("node").output().unwrap().stdout).unwrap().trim().to_string();
    assert!(!node.is_empty(), "the test needs Node on PATH");
    bench.engine.env.push(("WORKTRAIL_APP_NODE".into(), node));
    bench.engine.env.push(("WORKTRAIL_APP_AGENT".into(), concat!(env!("CARGO_MANIFEST_DIR"), "/../../test_scripts/fake-agent.cjs").into()));
    bench.run(&["init"]);
    let (window, shell) = open(&bench, cx);
    settle(window, &shell, cx);
    let mut view = None;
    let page = cx.open_window(size(px(820.), px(1400.)), |window, cx| {
        let made = cx.new(|cx| Settings::new(window, cx));
        view = Some(made.clone());
        Root::new(made, window, cx)
    });
    let view = view.unwrap();
    let on_page = |cx: &mut TestAppContext, act: &mut dyn FnMut(&mut gpui_kit::Window, &mut gpui_kit::App)| {
        cx.update_window(page.into(), |_, window, cx| act(window, cx)).unwrap();
        cx.run_until_parked();
        cx.update_window(page.into(), |_, window, cx| window.render_frame(cx)).unwrap();
    };
    let env = bench.base.join("home/.tool-agents/worktrail/.env");
    let kept = || std::fs::read_to_string(&env).unwrap_or_default();
    on_page(cx, &mut |window, cx| window.click("settings-tools", cx));
    on_page(cx, &mut |window, cx| {
        assert_eq!(window.find("tools-count").label(), Some("4 of 4 on"));
        assert_eq!(window.find("tool-row-send_email").label(), Some("send_email · changes · on"));
        assert_eq!(window.find("tool-row-read_node").label(), Some("read_node · reads · on"));
        assert_eq!(window.find("tools-state").label(), Some("Saved."));
        window.click("tool-send_email", cx);
    });
    // A switch is the page's until it is saved.
    on_page(cx, &mut |window, cx| {
        assert_eq!(window.find("tool-row-send_email").label(), Some("send_email · changes · off"));
        assert_eq!(window.find("tools-count").label(), Some("3 of 4 on"));
        assert!(window.find("tools-state").label().is_some_and(|state| state.starts_with("Not saved yet")));
        assert!(!kept().contains("TOOLS_OFF"));
        window.click("tools-revert", cx);
    });
    on_page(cx, &mut |window, cx| {
        assert_eq!(window.find("tools-count").label(), Some("4 of 4 on"));
        // A whole group off, one of it on again; the search narrows the list and switches nothing.
        window.click("tools-off-The mailbox", cx);
        window.click("tools-find", cx);
        window.input("search mailbox", cx);
    });
    on_page(cx, &mut |window, cx| {
        assert!(window.try_find("tool-row-read_node").is_none());
        assert_eq!(window.find("tool-row-search_mailbox").label(), Some("search_mailbox · reads · off"));
        window.click("tool-search_mailbox", cx);
    });
    on_page(cx, &mut |window, cx| {
        assert_eq!(window.find("tools-count").label(), Some("3 of 4 on"));
        window.click("tools-save", cx);
    });
    on_page(cx, &mut |window, cx| {
        assert_eq!(window.try_find("tools-problem").and_then(|line| line.label().map(str::to_string)), None);
        assert_eq!(window.find("tools-state").label(), Some("Saved."));
        assert!(kept().contains("WORKTRAIL_AGENT_TOOLS_OFF=send_email"), "{}", kept());
        // Everything on again, saved with Return.
        window.click("tools-all-on", cx);
    });
    on_page(cx, &mut |window, cx| {
        assert_eq!(window.find("tools-count").label(), Some("4 of 4 on"));
        window.click("tools-state", cx);
        window.press("enter", cx);
    });
    on_page(cx, &mut |window, _| assert_eq!(window.find("tools-state").label(), Some("Saved.")));
    assert!(!kept().contains("TOOLS_OFF"), "{}", kept());
    // Return in the search field saves nothing.
    on_page(cx, &mut |window, cx| {
        window.click("tools-find", cx);
        window.press("cmd-a", cx);
        window.press("backspace", cx);
    });
    on_page(cx, &mut |window, cx| {
        window.click("tool-rename_node", cx);
        window.click("tools-find", cx);
        window.press("enter", cx);
    });
    on_page(cx, &mut |window, cx| {
        assert!(window.find("tools-state").label().is_some_and(|state| state.starts_with("Not saved yet")));
        // Another page and back: what is switched is still there, and Return saves it with nothing clicked.
        window.click("settings-prompts", cx);
    });
    on_page(cx, &mut |window, cx| window.click("settings-tools", cx));
    on_page(cx, &mut |window, cx| {
        assert_eq!(window.find("tool-row-rename_node").label(), Some("rename_node · changes · off"));
        window.press("enter", cx);
    });
    on_page(cx, &mut |window, _| assert_eq!(window.find("tools-state").label(), Some("Saved.")));
    assert!(kept().contains("WORKTRAIL_AGENT_TOOLS_OFF=rename_node"), "{}", kept());
    // The question about starting the assistant again (put up here as "Save" does when answers are being written):
    // Escape saves nothing, switching back takes it away, Return saves.
    let tools = view.read_with(cx, |view, _| view.tools().unwrap());
    let ask = |cx: &mut TestAppContext| cx.update_window(page.into(), |_, window, cx| tools.update(cx, |tools, cx| tools.ask(window, cx))).unwrap();
    on_page(cx, &mut |window, cx| window.click("tool-read_node", cx));
    ask(cx);
    on_page(cx, &mut |window, cx| {
        assert!(window.try_find("tools-question").is_some());
        window.press("escape", cx);
    });
    on_page(cx, &mut |window, _| {
        assert!(window.try_find("tools-question").is_none());
        assert!(window.find("tools-state").label().is_some_and(|state| state.starts_with("Not saved yet")));
    });
    assert!(kept().contains("WORKTRAIL_AGENT_TOOLS_OFF=rename_node\n") || kept().ends_with("WORKTRAIL_AGENT_TOOLS_OFF=rename_node"), "{}", kept());
    ask(cx);
    on_page(cx, &mut |window, cx| window.click("tool-read_node", cx));
    on_page(cx, &mut |window, cx| {
        assert!(window.try_find("tools-question").is_none(), "a question with nothing to save");
        window.click("tool-read_node", cx);
    });
    ask(cx);
    on_page(cx, &mut |window, cx| window.press("enter", cx));
    on_page(cx, &mut |window, _| {
        assert!(window.try_find("tools-question").is_none());
        assert_eq!(window.find("tools-state").label(), Some("Saved."));
    });
    assert!(kept().contains("WORKTRAIL_AGENT_TOOLS_OFF=read_node,rename_node"), "{}", kept());
}

// The tenth slice: the Models page of Settings, against the stand-in for the assistant's program.

#[gpui_kit::test]
fn the_models_page_sets_a_provider_up_tries_a_model_and_makes_it_the_assistants(cx: &mut TestAppContext) {
    let mut bench = Bench::new("models");
    let node = String::from_utf8(std::process::Command::new("which").arg("node").output().unwrap().stdout).unwrap().trim().to_string();
    bench.engine.env.push(("WORKTRAIL_APP_NODE".into(), node));
    bench.engine.env.push(("WORKTRAIL_APP_AGENT".into(), concat!(env!("CARGO_MANIFEST_DIR"), "/../../test_scripts/fake-agent.cjs").into()));
    bench.run(&["init"]);
    let (window, shell) = open(&bench, cx);
    settle(window, &shell, cx);
    let page = settings_window(cx);
    let on_page = |cx: &mut TestAppContext, act: &mut dyn FnMut(&mut gpui_kit::Window, &mut gpui_kit::App)| {
        cx.update_window(page.into(), |_, window, cx| act(window, cx)).unwrap();
        cx.run_until_parked();
        cx.update_window(page.into(), |_, window, cx| window.render_frame(cx)).unwrap();
    };
    let env = bench.base.join("home/.tool-agents/worktrail/.env");
    let kept = || std::fs::read_to_string(&env).unwrap_or_default();
    on_page(cx, &mut |window, cx| window.click("settings-models", cx));
    on_page(cx, &mut |window, cx| {
        // The providers by what they are; the first that is set up is shown, with why it has no models.
        assert_eq!(window.find("provider-openai").label(), Some("OpenAI · not set up"));
        assert_eq!(window.find("provider-ollama").label(), Some("Ollama · problem"));
        assert_eq!(window.find("provider-vertex").label(), Some("Vertex · not set up"));
        assert_eq!(window.find("provider-name").label(), Some("Ollama"));
        assert!(window.find("provider-problem").label().is_some_and(|why| why.contains("does not answer")));
        window.click("provider-openai", cx);
    });
    on_page(cx, &mut |window, cx| {
        assert_eq!(window.find("provider-name").label(), Some("OpenAI"));
        assert!(window.try_find("provider-no-models").is_some());
        // Nothing written: nothing saved.
        window.click("provider-save", cx);
    });
    on_page(cx, &mut |window, cx| {
        assert!(window.find("models-problem").label().is_some_and(|why| why.contains("Nothing is written")));
        window.click("field-OPENAI_API_KEY", cx);
        window.input("sk-not-a-real-key", cx);
        window.press("enter", cx);
    });
    // The key is kept, never shown again, and the provider has its models.
    on_page(cx, &mut |window, cx| {
        assert_eq!(window.try_find("models-problem").and_then(|line| line.label().map(str::to_string)), None);
        assert_eq!(window.find("provider-openai").label(), Some("OpenAI · set up"));
        assert!(matches!(window.find("field-OPENAI_API_KEY").value(), None | Some("")));
        assert_eq!(window.find("model-gpt-small").label(), Some("gpt-small"));
        assert!(window.try_find("models-filter").is_none());
        window.click("model-gpt-large", cx);
    });
    assert!(kept().contains("OPENAI_API_KEY=sk-not-a-real-key"));
    assert!(!kept().contains("OPENAI_BASE_URL"));
    on_page(cx, &mut |window, cx| {
        assert_eq!(window.find("model-gpt-large").label(), Some("gpt-large · picked"));
        window.click("model-try", cx);
    });
    on_page(cx, &mut |window, cx| {
        assert_eq!(window.find("model-tried").label(), Some("failed · gpt-large: The model refused the key. (12 ms)"));
        window.click("model-gpt-small", cx);
    });
    on_page(cx, &mut |window, cx| {
        assert!(window.try_find("model-tried").is_none());
        window.click("model-try", cx);
    });
    on_page(cx, &mut |window, cx| {
        assert_eq!(window.find("model-tried").label(), Some("ok · gpt-small: pong (12 ms)"));
        window.click("model-use", cx);
    });
    on_page(cx, &mut |window, _| {
        assert_eq!(window.try_find("models-problem").and_then(|line| line.label().map(str::to_string)), None);
        assert_eq!(window.find("model-gpt-small").label(), Some("gpt-small · picked · in use"));
        assert_eq!(window.find("provider-openai").label(), Some("OpenAI · set up · in use"));
        assert!(window.try_find("model-used").is_some());
        assert!(window.try_find("model-use").is_none());
    });
    assert!(kept().contains("WORKTRAIL_AGENT_LLM_PROVIDER=openai") && kept().contains("WORKTRAIL_AGENT_LLM_MODEL=gpt-small"), "{}", kept());
}

#[gpui_kit::test]
fn the_models_page_says_why_the_providers_cannot_be_listed(cx: &mut TestAppContext) {
    let bench = Bench::new("models-none");
    bench.run(&["init"]);
    let (window, shell) = open(&bench, cx);
    settle(window, &shell, cx);
    let page = settings_window(cx);
    let on_page = |cx: &mut TestAppContext, act: &mut dyn FnMut(&mut gpui_kit::Window, &mut gpui_kit::App)| {
        cx.update_window(page.into(), |_, window, cx| act(window, cx)).unwrap();
        cx.run_until_parked();
        cx.update_window(page.into(), |_, window, cx| window.render_frame(cx)).unwrap();
    };
    on_page(cx, &mut |window, cx| window.click("settings-models", cx));
    on_page(cx, &mut |window, cx| {
        assert!(window.find("models-problem").label().is_some_and(|why| why.contains("WORKTRAIL_APP_AGENT")));
        window.click("models-again", cx);
    });
    on_page(cx, &mut |window, _| assert!(window.try_find("models-problem").is_some()));
}

#[gpui_kit::test]
fn the_models_page_marks_a_model_chosen_before_and_a_save_runs_the_assistants_program_a_known_number_of_times(cx: &mut TestAppContext) {
    let mut bench = Bench::new("models-start");
    let node = String::from_utf8(std::process::Command::new("which").arg("node").output().unwrap().stdout).unwrap().trim().to_string();
    let log = bench.base.join("agent-calls.log");
    bench.engine.env.push(("WORKTRAIL_APP_NODE".into(), node));
    bench.engine.env.push(("WORKTRAIL_APP_AGENT".into(), concat!(env!("CARGO_MANIFEST_DIR"), "/../../test_scripts/fake-agent.cjs").into()));
    bench.engine.env.push(("OPENAI_API_KEY".into(), "sk-not-a-real-key".into()));
    bench.engine.env.push(("FAKE_AGENT_LOG".into(), log.to_string_lossy().into_owned()));
    bench.run(&["init"]);
    bench.run(&["assistant", "use", "openai", "gpt-small"]);
    let (window, shell) = open(&bench, cx);
    settle(window, &shell, cx);
    let page = settings_window(cx);
    let on_page = |cx: &mut TestAppContext, act: &mut dyn FnMut(&mut gpui_kit::Window, &mut gpui_kit::App)| {
        cx.update_window(page.into(), |_, window, cx| act(window, cx)).unwrap();
        cx.run_until_parked();
        cx.update_window(page.into(), |_, window, cx| window.render_frame(cx)).unwrap();
    };
    let runs = || std::fs::read_to_string(&log).unwrap_or_default().lines().map(str::to_string).collect::<Vec<_>>();
    assert!(!runs().is_empty(), "the stand-in does not get the log's place");
    std::fs::remove_file(&log).unwrap();
    on_page(cx, &mut |window, cx| window.click("settings-models", cx));
    on_page(cx, &mut |window, _| {
        // The provider in use is the one shown, with its model marked.
        assert_eq!(window.find("provider-openai").label(), Some("OpenAI · set up · in use"));
        assert_eq!(window.find("provider-name").label(), Some("OpenAI"));
        assert_eq!(window.find("model-gpt-small").label(), Some("gpt-small · picked · in use"));
        assert!(window.try_find("model-used").is_some());
    });
    // The list, and the models of the one provider that is set up and has any (not of Groq, which lists models
    // without being set up).
    assert_eq!(runs(), ["catalog", "catalog"], "opening the page");
    on_page(cx, &mut |window, cx| window.click("provider-groq", cx));
    on_page(cx, &mut |window, cx| {
        assert!(window.try_find("provider-no-models").is_some());
        window.click("settings-general", cx);
    });
    std::fs::remove_file(&log).unwrap();
    on_page(cx, &mut |window, cx| {
        window.click("setting-WORKTRAIL_CLAUDE_MODEL", cx);
        window.input("claude-opus-5-5", cx);
        window.press("enter", cx);
    });
    on_page(cx, &mut |_, _| {});
    assert_eq!(runs(), ["catalog", "catalog"], "a save on the General page");
}

// The eleventh slice: linking meetings, and the nodes inside.

fn recording(bench: &Bench, name: &str) {
    let folder = bench.base.join("meetings").join(name);
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join(format!("{name}.transcript.txt")), "λόγια").unwrap();
    std::fs::write(folder.join(format!("{name}.mic.m4a")), "").unwrap();
}

#[gpui_kit::test]
fn the_sheet_links_the_chosen_recordings_and_the_lists_take_the_nodes_inside(cx: &mut TestAppContext) {
    let bench = Bench::new("link");
    bench.run(&["init"]);
    bench.node("", "Πελάτες", "folder");
    let project = bench.node("Πελάτες", "Έργο", "project");
    let topic = bench.node("Πελάτες/Έργο", "Θέμα", "topic");
    let (old, new) = ("recording-2026-11-10-10-00", "recording-2026-11-12-09-30");
    recording(&bench, old);
    recording(&bench, new);
    bench.run(&["meeting", "link", &format!("@{topic}"), old]);
    let (window, shell) = open(&bench, cx);
    settle(window, &shell, cx);
    let go = |cx: &mut TestAppContext, act: &mut dyn FnMut(&mut gpui_kit::Window, &mut gpui_kit::App)| {
        cx.update_window(window.into(), |_, window, cx| act(window, cx)).unwrap();
        cx.run_until_parked();
        settle(window, &shell, cx);
    };
    let linked = |node: &str| bench.run(&["meeting", "list", &format!("@{node}")]).as_array().unwrap().len();
    let shown = |cx: &mut TestAppContext| shell.read_with(cx, |shell, _| shell.model().view().meetings.len());
    go(cx, &mut |window, cx| window.click(gpui_kit::SharedString::from(format!("node-{project}")), cx));
    go(cx, &mut |window, cx| window.click("tab-meetings", cx));
    // The node has none of its own; with the nodes inside it shows the topic's, by the button and by the hot key.
    go(cx, &mut |window, cx| {
        assert!(window.try_find("meetings-none").is_some());
        window.click("include-subnodes", cx);
    });
    assert_eq!(shown(cx), 1);
    let key = key_of(ShortcutAction::IncludeSubnodes, cx);
    go(cx, &mut |window, cx| window.press(&key, cx));
    assert_eq!(shown(cx), 0);
    // The sheet, from the bar: both recordings, the newest first; "Not linked anywhere" leaves the one no node has.
    go(cx, &mut |window, cx| window.click("meetings-link", cx));
    go(cx, &mut |_, _| {});
    go(cx, &mut |window, cx| {
        assert_eq!(window.find("form-title").label(), Some("Link meetings to this node"));
        // A row says where its recording is linked already.
        assert!(window.find(gpui_kit::SharedString::from(format!("link-{old}"))).label().is_some_and(|label| label.ends_with("linked in Πελάτες/Έργο/Θέμα")));
        assert!(window.try_find(gpui_kit::SharedString::from(format!("link-{new}"))).is_some());
        // Return with nothing chosen links nothing and the sheet stays.
        window.press("enter", cx);
    });
    go(cx, &mut |window, cx| {
        assert!(window.try_find("form-title").is_some());
        window.click("link-unlinked", cx);
    });
    go(cx, &mut |window, cx| {
        assert!(window.try_find(gpui_kit::SharedString::from(format!("link-{old}"))).is_none());
        // The search is by name, folder or date.
        window.input("2026-11-10", cx);
    });
    go(cx, &mut |window, cx| {
        assert!(window.try_find("link-none").is_some());
        window.press("cmd-a", cx);
        window.press("backspace", cx);
    });
    go(cx, &mut |window, cx| window.click(gpui_kit::SharedString::from(format!("link-{new}")), cx));
    go(cx, &mut |window, cx| {
        assert!(window.find(gpui_kit::SharedString::from(format!("link-{new}"))).label().is_some_and(|label| label.ends_with("· chosen")));
        assert_eq!(window.find("form-yes").label(), Some("Link"));
        window.click("form-extra", cx);
        window.input("πρώτη", cx);
        window.press("enter", cx);
    });
    go(cx, &mut |window, _| assert!(window.try_find("form-title").is_none()));
    assert_eq!((linked(&project), shown(cx)), (1, 1));
    assert_eq!(bench.run(&["meeting", "list", &format!("@{project}")])[0]["note"], "πρώτη");
    // Again, from the Node menu (the operation has no key of its own): "Not linked anywhere" was remembered; with "also move" the recording goes into the node.
    go(cx, &mut |window, cx| window.dispatch_action(Box::new(worktrail_gpui::keys::Operate::of(ShortcutAction::LinkMeeting)), cx));
    go(cx, &mut |_, _| {});
    go(cx, &mut |window, cx| {
        assert!(window.try_find("link-none").is_some(), "the one recording no node has is linked now, and the other is hidden");
        window.click("link-unlinked", cx);
    });
    // What is linked to this node says so and cannot be chosen again.
    go(cx, &mut |window, cx| {
        assert!(window.find(gpui_kit::SharedString::from(format!("link-{new}"))).label().is_some_and(|label| label.contains("linked to this node")));
        window.click(gpui_kit::SharedString::from(format!("link-{new}")), cx);
    });
    go(cx, &mut |window, cx| {
        assert!(window.find(gpui_kit::SharedString::from(format!("link-{new}"))).label().is_some_and(|label| !label.ends_with("· chosen")));
        window.click(gpui_kit::SharedString::from(format!("link-{old}")), cx);
    });
    // A chosen recording that the search leaves out is still chosen, and the sheet says so.
    go(cx, &mut |window, cx| {
        window.input("2026-11-12", cx);
    });
    go(cx, &mut |window, cx| {
        assert_eq!(window.find("link-unseen").label(), Some("1 chosen is not in the list as it is shown."));
        window.press("cmd-a", cx);
        window.press("backspace", cx);
    });
    go(cx, &mut |window, cx| {
        assert!(window.try_find("link-unseen").is_none());
        window.click("link-move", cx);
    });
    go(cx, &mut |window, cx| {
        assert_eq!(window.find("form-yes").label(), Some("Link and Move"));
        window.click("form-yes", cx);
    });
    go(cx, &mut |window, _| assert!(window.try_find("form-title").is_none()));
    assert_eq!(linked(&project), 2);
    assert!(!bench.base.join("meetings").join(old).exists(), "the recording was to move into the node");
    let kept = std::fs::read_to_string(start::preferences_file(&bench.base.join("home").to_string_lossy())).unwrap();
    let kept: serde_json::Value = serde_json::from_str(&kept).unwrap();
    assert_eq!((&kept["view.meetings.move"], kept["view.meetings.unlinkedOnly"].as_bool().unwrap_or(false)), (&serde_json::json!(true), false), "{kept}");
}

#[gpui_kit::test]
fn with_the_nodes_inside_a_rows_action_changes_the_node_the_row_is_of(cx: &mut TestAppContext) {
    let bench = Bench::new("inside");
    bench.run(&["init"]);
    let project = bench.node("/", "Έργο", "project");
    let topic = bench.node("Έργο", "Θέμα", "topic");
    // The same name in both, so that an action on the wrong node would have something to change.
    let source = bench.base.join("a.txt");
    std::fs::write(&source, "κείμενο").unwrap();
    bench.run(&["doc", "add", &format!("@{project}"), &source.to_string_lossy()]);
    bench.run(&["doc", "add", &format!("@{topic}"), &source.to_string_lossy()]);
    bench.run(&["email", "add", &format!("@{project}"), "m1"]);
    bench.run(&["email", "add", &format!("@{topic}"), "m1"]);
    let (window, shell) = open(&bench, cx);
    settle(window, &shell, cx);
    step(window, &shell, cx, |window, cx| window.click(format!("node-{project}"), cx));
    step(window, &shell, cx, |window, cx| window.click("tab-documents", cx));
    step(window, &shell, cx, |window, cx| window.click("include-subnodes", cx));
    let of = |list: &str, node: &str, field: &str| -> Vec<bool> { bench.run(&[list, "list", &format!("@{node}")]).as_array().unwrap().iter().map(|row| row[field].as_bool().unwrap_or(false)).collect() };
    let (documents, emails, attachments) = shell.read_with(cx, |shell, _| {
        let view = shell.model().view();
        (view.documents.clone(), view.emails.clone(), view.attachments.clone())
    });
    assert_eq!((documents.len(), emails.len()), (2, 2));
    let inside = |node: &str| node.ends_with("/Θέμα");
    let document = documents.iter().find(|one| inside(&one.node)).unwrap().file.clone();
    step(window, &shell, cx, |window, cx| window.dispatch_action(ask_row("document", &document, "history"), cx));
    assert_eq!((of("doc", &topic, "archived"), of("doc", &project, "archived")), (vec![true], vec![false]));
    step(window, &shell, cx, |window, cx| window.click("tab-emails", cx));
    let email = emails.iter().find(|one| inside(&one.node)).unwrap().id();
    step(window, &shell, cx, |window, cx| window.dispatch_action(ask_row("email", &email, "hide"), cx));
    assert_eq!((of("email", &topic, "hidden"), of("email", &project, "hidden")), (vec![true], vec![false]));
    // Documents by email, with the nodes inside shown: the document of the topic goes from the project (the tool
    // takes a document of the node or of a node under it), together with the project's own of the same name.
    step(window, &shell, cx, |window, cx| window.click("tab-documents", cx));
    step(window, &shell, cx, |window, cx| window.dispatch_action(ask_row("document", &document, "mail"), cx));
    step(window, &shell, cx, |window, cx| {
        let other = (0..2).find(|ix| window.find(gpui_kit::SharedString::from(format!("mail-doc-{ix}"))).label().is_some_and(|label| label.ends_with("not ticked"))).unwrap();
        window.click(gpui_kit::SharedString::from(format!("mail-doc-{other}")), cx);
    });
    step(window, &shell, cx, |window, cx| window.press("enter", cx));
    step(window, &shell, cx, |window, _| assert!(window.try_find("form-title").is_none()));
    let drafts: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(bench.base.join("mail/drafts.json")).unwrap()).unwrap();
    assert_eq!(drafts["d1"]["attachments"].as_array().map(Vec::len), Some(2), "{drafts}");
    if let Some(attachment) = attachments.iter().find(|one| inside(&one.node)) {
        let file = attachment.file.clone();
        step(window, &shell, cx, |window, cx| window.click("tab-attachments", cx));
        step(window, &shell, cx, |window, cx| window.dispatch_action(ask_row("attachment", &file, "history"), cx));
        let archived = |node: &str| of("attachment", node, "archived").into_iter().filter(|on| *on).count();
        assert_eq!((archived(&topic), archived(&project)), (1, 0));
    } else {
        panic!("the stand-in's message has no attachment to try");
    }
}

// The twelfth slice: the Project Explorer put away, a note by its key, Claude Code.

#[gpui_kit::test]
fn the_explorer_is_put_away_a_note_is_added_by_its_key_and_claude_code_needs_its_settings(cx: &mut TestAppContext) {
    let bench = Bench::new("ops");
    bench.run(&["init"]);
    let node = bench.node("/", "Case", "project");
    let (window, shell) = open(&bench, cx);
    settle(window, &shell, cx);
    step(window, &shell, cx, |window, cx| window.click(format!("node-{node}"), cx));
    // A note: written, then the operation's key adds it and empties the field; with nothing written it adds nothing.
    let key = key_of(ShortcutAction::AddNote, cx);
    step(window, &shell, cx, |window, cx| window.press(&key, cx));
    step(window, &shell, cx, |window, cx| {
        window.click("note", cx);
        window.input("μια σημείωση", cx);
        window.press(&key, cx);
    });
    cx.update(|cx| assert_eq!(shell.read(cx).note_text(cx), ""));
    let notes = bench.run(&["note", "show", &format!("@{node}")]).to_string();
    assert_eq!(notes.matches("μια σημείωση").count(), 1, "{notes}");
    // The Project Explorer goes away and comes back by its key; that it is away is kept.
    let key = key_of(ShortcutAction::ToggleSidebar, cx);
    step(window, &shell, cx, |window, cx| window.press(&key, cx));
    step(window, &shell, cx, |window, _| assert!(window.try_find(gpui_kit::SharedString::from(format!("node-{node}"))).is_none() && window.try_find("note").is_some()));
    let kept: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(start::preferences_file(&bench.base.join("home").to_string_lossy())).unwrap()).unwrap();
    assert_eq!(kept["view.explorer.hidden"], serde_json::json!(true), "{kept}");
    step(window, &shell, cx, |window, cx| window.press(&key, cx));
    step(window, &shell, cx, |window, _| assert!(window.try_find(gpui_kit::SharedString::from(format!("node-{node}"))).is_some()));
    // Claude Code: with nothing set for it, the tool says which setting is missing and nothing is started.
    let key = key_of(ShortcutAction::OpenClaude, cx);
    let said = refused(window, &shell, cx, |window, cx| window.press(&key, cx));
    assert!(said.contains("WORKTRAIL_CLAUDE_TERMINAL"), "{said}");
}

#[gpui_kit::test]
fn with_the_explorer_away_the_window_still_hears_its_keys(cx: &mut TestAppContext) {
    let bench = Bench::new("away");
    bench.run(&["init"]);
    let node = bench.node("/", "Case", "project");
    // Kept from an earlier run: the Project Explorer was away.
    let kept = start::preferences_file(&bench.base.join("home").to_string_lossy());
    std::fs::create_dir_all(kept.parent().unwrap()).unwrap();
    std::fs::write(&kept, r#"{"view.explorer.hidden": true}"#).unwrap();
    let (window, shell) = open(&bench, cx);
    settle(window, &shell, cx);
    let row = || gpui_kit::SharedString::from(format!("node-{node}"));
    // With no node shown the Project Explorer is there whatever was kept: there is nothing else to work with.
    step(window, &shell, cx, |window, cx| window.click(row(), cx));
    // A node is shown: now it is away, and the keys are not left in it.
    step(window, &shell, cx, |window, _| assert!(window.try_find(row()).is_none()));
    let toggle = key_of(ShortcutAction::ToggleSidebar, cx);
    step(window, &shell, cx, |window, cx| window.press(&toggle, cx));
    step(window, &shell, cx, |window, cx| {
        assert!(window.try_find(row()).is_some());
        window.press(&toggle, cx);
    });
    // A sheet closed with Escape, then a question answered with Escape: the keys still reach the window.
    let new = key_of(ShortcutAction::NewNode, cx);
    step(window, &shell, cx, |window, cx| window.press(&new, cx));
    step(window, &shell, cx, |window, cx| {
        assert!(window.try_find("form-title").is_some());
        window.press("escape", cx);
    });
    let trash = key_of(ShortcutAction::MoveToTrash, cx);
    step(window, &shell, cx, |window, cx| window.press(&trash, cx));
    step(window, &shell, cx, |window, cx| {
        assert!(window.try_find("confirmation-title").is_some());
        window.press("escape", cx);
    });
    step(window, &shell, cx, |window, cx| {
        assert!(window.try_find(row()).is_none());
        window.press(&toggle, cx);
    });
    step(window, &shell, cx, |window, cx| {
        assert!(window.try_find(row()).is_some());
        window.press(&toggle, cx);
    });
    // The search field is the Project Explorer's: its key brings the Explorer back.
    let search = key_of(ShortcutAction::Search, cx);
    step(window, &shell, cx, |window, cx| window.press(&search, cx));
    step(window, &shell, cx, |window, _| assert!(window.try_find(row()).is_some()));
}

#[gpui_kit::test]
fn another_tree_folder_replaces_what_the_window_shows(cx: &mut TestAppContext) {
    let bench = Bench::new("other-tree");
    bench.run(&["init"]);
    let node = bench.node("/", "Case", "project");
    let other = bench.base.join("other");
    std::fs::create_dir_all(&other).unwrap();
    let other = other.to_string_lossy().into_owned();
    bench.run(&["init", "--root", &other]);
    bench.run(&["node", "add", "/", "Άλλο", "--kind", "project", "--root", &other]);
    let (window, shell) = open(&bench, cx);
    settle(window, &shell, cx);
    step(window, &shell, cx, |window, cx| window.click(format!("node-{node}"), cx));
    // What the folder chooser does with the chosen folder (the system's panel itself cannot be driven here).
    let (model, home) = (shell.read_with(cx, |shell, _| shell.model().clone()), bench.base.join("home").to_string_lossy().into_owned());
    model.offer_root(&other, &home);
    cx.run_until_parked();
    settle(window, &shell, cx);
    step(window, &shell, cx, |_, _| {});
    let view = shell.read_with(cx, |shell, _| shell.model().view());
    assert_eq!(view.selection, None);
    assert_eq!(view.roots.iter().map(|root| root.title.clone()).collect::<Vec<_>>(), ["Άλλο"]);
    step(window, &shell, cx, |window, _| assert!(window.try_find(gpui_kit::SharedString::from(format!("node-{node}"))).is_none()));
}

// The thirteenth slice: which folders are in the tree.

#[gpui_kit::test]
fn the_folders_sheet_makes_ticked_folders_nodes_and_lets_unticked_nodes_leave(cx: &mut TestAppContext) {
    let bench = Bench::new("folders");
    bench.run(&["init"]);
    let node = bench.node("/", "Case", "project");
    let root = bench.run(&["scan", "--depth", "1"])["folder"].as_str().unwrap().to_string();
    for folder in ["Loose/Inner/Leaf", "Other", "Case/Sub"] {
        std::fs::create_dir_all(std::path::Path::new(&root).join(folder)).unwrap();
    }
    let (window, shell) = open(&bench, cx);
    settle(window, &shell, cx);
    let go = |cx: &mut TestAppContext, act: &mut dyn FnMut(&mut gpui_kit::Window, &mut gpui_kit::App)| {
        cx.update_window(window.into(), |_, window, cx| act(window, cx)).unwrap();
        cx.run_until_parked();
        settle(window, &shell, cx);
    };
    let paths = || {
        fn walk(nodes: &serde_json::Value, out: &mut Vec<String>) {
            for node in nodes.as_array().into_iter().flatten() {
                if !node["node"].is_null() {
                    out.push(format!("{}={}", node["path"].as_str().unwrap(), node["node"]["kind"].as_str().unwrap()));
                }
                walk(&node["children"], out);
            }
        }
        let mut out = Vec::new();
        walk(&bench.run(&["scan", "--depth", "6"])["children"], &mut out);
        out.sort();
        out
    };
    assert_eq!(paths(), ["Case=project"]);
    let key = key_of(ShortcutAction::AddExistingFolders, cx);
    go(cx, &mut |window, cx| window.press(&key, cx));
    go(cx, &mut |_, _| {});
    go(cx, &mut |window, cx| {
        assert_eq!(window.find("form-title").label(), Some("Which folders are in the tree"));
        assert_eq!(window.find("folder-row-Case").label(), Some("Case · ticked · In the tree · Project"));
        assert_eq!(window.find("folder-row-Loose").label(), Some("Loose · not ticked"));
        // Return with nothing decided does nothing, and the sheet stays.
        window.press("enter", cx);
    });
    go(cx, &mut |window, cx| {
        assert!(window.try_find("form-title").is_some());
        window.click("folder-open-Loose", cx);
    });
    go(cx, &mut |window, cx| window.click("folder-open-Loose/Inner", cx));
    go(cx, &mut |window, cx| window.click("folder-tick-Loose/Inner/Leaf", cx));
    go(cx, &mut |window, cx| {
        assert_eq!(window.find("folder-row-Loose").label(), Some("Loose · not ticked · Becomes a folder of the tree"));
        assert_eq!(window.find("folders-summary").label(), Some("1 folder(s) become nodes, and 2 above them become folders of the tree."));
        window.click("folder-kind-topic-Loose/Inner/Leaf", cx);
        window.click("folder-tick-Other", cx);
    });
    go(cx, &mut |window, cx| {
        assert_eq!(window.find("form-yes").label(), Some("Add to Tree"));
        window.press("enter", cx);
    });
    go(cx, &mut |window, _| assert!(window.try_find("form-title").is_none()));
    assert_eq!(paths(), ["Case=project", "Loose/Inner/Leaf=topic", "Loose/Inner=folder", "Loose=folder", "Other=project"]);
    // The folders inside one node; and a node unticked leaves the tree while its folder stays.
    go(cx, &mut |window, cx| window.click(gpui_kit::SharedString::from(format!("node-{node}")), cx));
    let key = key_of(ShortcutAction::AddFoldersInside, cx);
    go(cx, &mut |window, cx| window.press(&key, cx));
    go(cx, &mut |_, _| {});
    go(cx, &mut |window, cx| {
        assert_eq!(window.find("form-title").label(), Some("Which folders inside “Case” are in the tree"));
        assert!(window.try_find("folder-row-Other").is_none());
        window.click("folders-all-topic", cx);
    });
    // Each of the marks of the bar ticks all, "Clear Everything" unticks all.
    go(cx, &mut |window, cx| {
        assert!(window.find("folder-row-Case/Sub").label().is_some_and(|label| label.contains("· ticked")));
        window.click("folders-clear", cx);
    });
    go(cx, &mut |window, cx| {
        assert!(window.find("folder-row-Case/Sub").label().is_some_and(|label| label.contains("not ticked")));
        window.click("folders-all-project", cx);
    });
    go(cx, &mut |window, cx| {
        assert!(window.find("folder-row-Case/Sub").label().is_some_and(|label| label.contains("· ticked")));
        window.click("folders-all-folder", cx);
    });
    go(cx, &mut |window, cx| {
        assert_eq!(window.find("folder-row-Case/Sub").label(), Some("Case/Sub · ticked".replace("Case/Sub ·", "Sub ·").as_str()));
        window.click("form-yes", cx);
    });
    go(cx, &mut |window, _| assert!(window.try_find("form-title").is_none()));
    assert!(paths().contains(&"Case/Sub=folder".to_string()));
    let key = key_of(ShortcutAction::AddExistingFolders, cx);
    go(cx, &mut |window, cx| window.press(&key, cx));
    go(cx, &mut |_, _| {});
    go(cx, &mut |window, cx| window.click("folder-tick-Other", cx));
    go(cx, &mut |window, cx| {
        assert_eq!(window.find("folder-row-Other").label(), Some("Other · not ticked · Leaves the tree · the folder stays"));
        assert_eq!(window.find("form-yes").label(), Some("Apply"));
        // Escape leaves everything as it was.
        window.press("escape", cx);
    });
    go(cx, &mut |window, _| assert!(window.try_find("form-title").is_none()));
    assert!(paths().contains(&"Other=project".to_string()));
    go(cx, &mut |window, cx| window.press(&key, cx));
    go(cx, &mut |_, _| {});
    go(cx, &mut |window, cx| window.click("folder-tick-Other", cx));
    go(cx, &mut |window, cx| window.press("enter", cx));
    go(cx, &mut |window, _| assert!(window.try_find("form-title").is_none()));
    assert!(!paths().iter().any(|path| path.starts_with("Other")));
    assert!(std::path::Path::new(&root).join("Other").is_dir());
}

#[gpui_kit::test]
fn a_folder_that_is_no_tree_yet_offers_its_folders_and_becomes_one(cx: &mut TestAppContext) {
    let bench = Bench::new("fresh");
    bench.run(&["init"]);
    let fresh = bench.base.join("fresh");
    std::fs::create_dir_all(fresh.join("Πρώτο")).unwrap();
    let empty = bench.base.join("empty");
    std::fs::create_dir_all(&empty).unwrap();
    let (window, shell) = open(&bench, cx);
    settle(window, &shell, cx);
    let go = |cx: &mut TestAppContext, act: &mut dyn FnMut(&mut gpui_kit::Window, &mut gpui_kit::App)| {
        cx.update_window(window.into(), |_, window, cx| act(window, cx)).unwrap();
        cx.run_until_parked();
        settle(window, &shell, cx);
    };
    let (model, home) = (shell.read_with(cx, |shell, _| shell.model().clone()), bench.base.join("home").to_string_lossy().into_owned());
    // What the folder chooser does with a folder that holds no tree: its folders are offered.
    model.offer_root(&fresh.to_string_lossy(), &home);
    go(cx, &mut |_, _| {});
    go(cx, &mut |_, _| {});
    go(cx, &mut |window, cx| {
        assert_eq!(window.find("form-title").label(), Some("Which folders are in the tree"));
        assert_eq!(window.find("folder-row-Πρώτο").label(), Some("Πρώτο · not ticked"));
        window.click("folder-tick-Πρώτο", cx);
    });
    go(cx, &mut |window, cx| window.press("enter", cx));
    go(cx, &mut |window, _| assert!(window.try_find("form-title").is_none()));
    assert!(fresh.join("worktree.json").is_file());
    assert_eq!(shell.read_with(cx, |shell, _| shell.model().view().roots.iter().map(|root| root.title.clone()).collect::<Vec<_>>()), ["Πρώτο"]);
    // A folder with nothing in it: the sheet says so, Escape closes it, and the window still answers.
    model.offer_root(&empty.to_string_lossy(), &home);
    go(cx, &mut |_, _| {});
    go(cx, &mut |_, _| {});
    go(cx, &mut |window, cx| {
        assert!(window.find("folders-none").label().is_some_and(|said| said.starts_with("This folder has no subfolders")));
        window.press("escape", cx);
    });
    go(cx, &mut |window, cx| {
        assert!(window.try_find("form-title").is_none());
        // The folder holds no tree: the window offers to make one there.
        window.click("create-root", cx);
    });
    go(cx, &mut |_, _| {});
    assert!(empty.join("worktree.json").is_file());
}

#[gpui_kit::test]
fn project_collections_from_disk_are_added_asked_about_when_synced_and_leave_without_their_folder(cx: &mut TestAppContext) {
    let bench = Bench::new("tops");
    bench.run(&["init"]);
    let outside = bench.base.join("outside/Αρχείο");
    std::fs::create_dir_all(&outside).unwrap();
    let synced = bench.base.join("home/Library/CloudStorage/OneDrive-Work/Κοινά");
    std::fs::create_dir_all(&synced).unwrap();
    let (outside, synced) = (outside.to_string_lossy().into_owned(), synced.to_string_lossy().into_owned());
    let (window, shell) = open(&bench, cx);
    settle(window, &shell, cx);
    let go = |cx: &mut TestAppContext, act: &mut dyn FnMut(&mut gpui_kit::Window, &mut gpui_kit::App)| {
        cx.update_window(window.into(), |_, window, cx| act(window, cx)).unwrap();
        cx.run_until_parked();
        settle(window, &shell, cx);
    };
    let tops = || bench.run(&["top", "list"]).as_array().unwrap().len();
    let (model, home) = (shell.read_with(cx, |shell, _| shell.model().clone()), bench.base.join("home").to_string_lossy().into_owned());
    // What the folder chooser does with the chosen folders: a plain one is added at once, and the sheet shows it.
    model.offer_top_folders(std::slice::from_ref(&outside), &home);
    go(cx, &mut |_, _| {});
    go(cx, &mut |_, _| {});
    assert_eq!(tops(), 1);
    go(cx, &mut |window, cx| {
        assert_eq!(window.find("folder-row-Αρχείο").label(), Some(format!("Αρχείο · ticked · In the tree · Folder · {outside}").as_str()));
        window.click("folder-tick-Αρχείο", cx);
    });
    go(cx, &mut |window, cx| {
        assert_eq!(window.find("folder-row-Αρχείο").label(), Some("Αρχείο · not ticked · Leaves the tree · the folder stays where it is"));
        window.press("enter", cx);
    });
    go(cx, &mut |window, _| assert!(window.try_find("form-title").is_none()));
    assert_eq!(tops(), 0);
    assert!(std::path::Path::new(&outside).is_dir());
    // A synced one waits for a yes: Escape adds nothing, Return adds.
    for (key, added) in [("escape", 0), ("enter", 1)] {
        model.offer_top_folders(std::slice::from_ref(&synced), &home);
        go(cx, &mut |_, _| {});
        go(cx, &mut |window, cx| {
            assert_eq!(window.find("confirmation-title").label(), Some("Some of these folders are synced"));
            window.press(key, cx);
        });
        go(cx, &mut |_, _| {});
        assert_eq!(tops(), added, "{key}");
    }
}

#[gpui_kit::test]
fn a_folder_many_levels_down_is_read_when_opened_and_added_under_its_own_path(cx: &mut TestAppContext) {
    let bench = Bench::new("deep");
    bench.run(&["init"]);
    let node = bench.node("/", "Case", "project");
    let root = bench.run(&["scan", "--depth", "1"])["folder"].as_str().unwrap().to_string();
    std::fs::create_dir_all(std::path::Path::new(&root).join("Case/a/b/c/d/e")).unwrap();
    let (window, shell) = open(&bench, cx);
    settle(window, &shell, cx);
    let go = |cx: &mut TestAppContext, act: &mut dyn FnMut(&mut gpui_kit::Window, &mut gpui_kit::App)| {
        cx.update_window(window.into(), |_, window, cx| act(window, cx)).unwrap();
        cx.run_until_parked();
        settle(window, &shell, cx);
    };
    go(cx, &mut |window, cx| window.click(gpui_kit::SharedString::from(format!("node-{node}")), cx));
    let key = key_of(ShortcutAction::AddFoldersInside, cx);
    go(cx, &mut |window, cx| window.press(&key, cx));
    go(cx, &mut |_, _| {});
    for path in ["Case/a", "Case/a/b", "Case/a/b/c", "Case/a/b/c/d"] {
        go(cx, &mut |window, cx| window.click(gpui_kit::SharedString::from(format!("folder-open-{path}")), cx));
        go(cx, &mut |_, _| {});
    }
    go(cx, &mut |window, cx| window.click("folder-tick-Case/a/b/c/d/e", cx));
    go(cx, &mut |window, cx| window.press("enter", cx));
    go(cx, &mut |window, _| assert!(window.try_find("form-title").is_none()));
    let shown = bench.run(&["node", "show", "Case/a/b/c/d/e"]);
    assert_eq!(shown["kind"], "project", "{shown}");
}

// The fourteenth slice: what a comparison with the folders found, and the marks of a folder's subfolders.

#[gpui_kit::test]
fn the_comparison_with_the_folders_says_what_it_found_and_leads_to_the_folders_of_the_node(cx: &mut TestAppContext) {
    let bench = Bench::new("updated");
    bench.run(&["init"]);
    let node = bench.node("/", "Case", "project");
    let root = bench.run(&["scan", "--depth", "1"])["folder"].as_str().unwrap().to_string();
    let (window, shell) = open(&bench, cx);
    settle(window, &shell, cx);
    let go = |cx: &mut TestAppContext, act: &mut dyn FnMut(&mut gpui_kit::Window, &mut gpui_kit::App)| {
        cx.update_window(window.into(), |_, window, cx| act(window, cx)).unwrap();
        cx.run_until_parked();
        settle(window, &shell, cx);
    };
    go(cx, &mut |window, cx| window.click(gpui_kit::SharedString::from(format!("node-{node}")), cx));
    let key = key_of(ShortcutAction::UpdateFromFolders, cx);
    // Nothing changed outside: the sheet says so and has nothing to choose.
    go(cx, &mut |window, cx| window.press(&key, cx));
    go(cx, &mut |window, cx| {
        assert_eq!(window.find("form-title").label(), Some("“Case” was compared with its folders"));
        assert!(window.try_find("updated-nothing").is_some() && window.try_find("updated-choose").is_none() && window.try_find("form-no").is_none());
        window.press("enter", cx);
    });
    go(cx, &mut |window, _| assert!(window.try_find("form-title").is_none()));
    // Two folders made outside, with subfolders: they are new, and none is a node.
    for folder in ["Case/Παραδοτέα/Α", "Case/Παραδοτέα/Β", "Case/Άλλο"] {
        std::fs::create_dir_all(std::path::Path::new(&root).join(folder)).unwrap();
    }
    go(cx, &mut |window, cx| window.press(&key, cx));
    go(cx, &mut |window, cx| {
        let found = window.find("updated-0").label().map(str::to_string).unwrap_or_default();
        assert!(found.starts_with("New folders that are not nodes (") && found.contains("Case/Άλλο") && found.contains("Case/Παραδοτέα"), "{found}");
        assert!(window.find("updated-plain").label().is_some_and(|said| said.contains("folder(s) here are not nodes") && said.contains("of them new")));
        window.click("updated-choose", cx);
    });
    go(cx, &mut |_, _| {});
    go(cx, &mut |window, cx| {
        assert_eq!(window.find("form-title").label(), Some("Which folders inside “Case” are in the tree"));
        // No project collections from here: that button is the whole tree's.
        assert!(window.try_find("folders-collections").is_none());
        // The menu of a folder's row marks its subfolders, and clears them.
        window.dispatch_action(Box::new(worktrail_gpui::adopt::FolderDo { path: "Case/Παραδοτέα".into(), what: "topic".into() }), cx);
    });
    go(cx, &mut |window, cx| {
        assert_eq!(window.find("folder-row-Case/Παραδοτέα/Α").label(), Some("Α · ticked"));
        assert_eq!(window.find("folder-row-Case/Παραδοτέα").label(), Some("Παραδοτέα · not ticked · Becomes a folder of the tree"));
        window.dispatch_action(Box::new(worktrail_gpui::adopt::FolderDo { path: "Case/Παραδοτέα".into(), what: "clear".into() }), cx);
    });
    go(cx, &mut |window, cx| {
        assert_eq!(window.find("folder-row-Case/Παραδοτέα/Α").label(), Some("Α · not ticked"));
        window.dispatch_action(Box::new(worktrail_gpui::adopt::FolderDo { path: "Case/Παραδοτέα".into(), what: "topic".into() }), cx);
    });
    go(cx, &mut |window, cx| window.press("enter", cx));
    go(cx, &mut |window, _| assert!(window.try_find("form-title").is_none()));
    for path in ["Case/Παραδοτέα/Α", "Case/Παραδοτέα/Β"] {
        assert_eq!(bench.run(&["node", "show", path])["kind"], "topic");
    }
    // The whole tree's sheet has the button for folders from elsewhere on the disk.
    let key = key_of(ShortcutAction::AddExistingFolders, cx);
    go(cx, &mut |window, cx| window.press(&key, cx));
    go(cx, &mut |_, _| {});
    go(cx, &mut |window, cx| {
        assert!(window.try_find("folders-collections").is_some());
        window.press("escape", cx);
    });
}

#[gpui_kit::test]
fn the_folders_sheet_reads_its_list_again_when_the_tool_refuses_what_was_decided(cx: &mut TestAppContext) {
    let bench = Bench::new("refused-folders");
    bench.run(&["init"]);
    bench.node("/", "Case", "project");
    let root = bench.run(&["scan", "--depth", "1"])["folder"].as_str().unwrap().to_string();
    let gone = std::path::Path::new(&root).join("Φεύγει");
    std::fs::create_dir_all(&gone).unwrap();
    let (window, shell) = open(&bench, cx);
    settle(window, &shell, cx);
    let go = |cx: &mut TestAppContext, act: &mut dyn FnMut(&mut gpui_kit::Window, &mut gpui_kit::App)| {
        cx.update_window(window.into(), |_, window, cx| act(window, cx)).unwrap();
        cx.run_until_parked();
        settle(window, &shell, cx);
    };
    // The comparison of the whole tree (no node is chosen), and from it the whole tree's folders.
    let key = key_of(ShortcutAction::UpdateFromFolders, cx);
    go(cx, &mut |window, cx| window.press(&key, cx));
    go(cx, &mut |window, cx| {
        assert_eq!(window.find("form-title").label(), Some("The tree was compared with its folders"));
        window.click("updated-choose", cx);
    });
    go(cx, &mut |_, _| {});
    go(cx, &mut |window, cx| {
        assert_eq!(window.find("form-title").label(), Some("Which folders are in the tree"));
        window.click("folder-tick-Φεύγει", cx);
    });
    // The folder goes away outside before the answer: the tool refuses, the sheet stays and shows what is there now.
    std::fs::remove_dir(&gone).unwrap();
    let said = refused(window, &shell, cx, |window, cx| window.press("enter", cx));
    assert!(said.contains("Φεύγει"), "{said}");
    cx.update_window(window.into(), |_, window, cx| window.render_frame(cx)).unwrap();
    cx.run_until_parked();
    cx.update_window(window.into(), |_, window, cx| {
        window.render_frame(cx);
        assert!(window.try_find("form-title").is_some() && window.try_find("form-problem").is_some());
        assert!(window.try_find("folder-row-Φεύγει").is_none() && window.try_find("folder-row-Case").is_some());
    })
    .unwrap();
}

// The fifteenth slice: documents sent by email (a draft; nothing is sent from here).

#[gpui_kit::test]
fn documents_are_given_to_a_new_email_as_a_draft_of_the_mail_command(cx: &mut TestAppContext) {
    let bench = Bench::new("mail-docs");
    bench.run(&["init"]);
    let node = bench.node("/", "Case", "project");
    for name in ["a.txt", "b.txt"] {
        let source = bench.base.join(name);
        std::fs::write(&source, "κείμενο").unwrap();
        bench.run(&["doc", "add", &format!("@{node}"), &source.to_string_lossy()]);
    }
    let (window, shell) = open(&bench, cx);
    settle(window, &shell, cx);
    step(window, &shell, cx, |window, cx| window.click(format!("node-{node}"), cx));
    step(window, &shell, cx, |window, cx| window.click("tab-documents", cx));
    let drafts = || std::fs::read_to_string(bench.base.join("mail/drafts.json")).unwrap_or_default();
    // From the bar nothing is ticked: Return makes no email.
    step(window, &shell, cx, |window, cx| window.click("documents-mail", cx));
    step(window, &shell, cx, |window, cx| {
        assert_eq!(window.find("form-title").label(), Some("Send documents by email"));
        assert_eq!(window.find("mail-doc-0").label(), Some("a.txt · not ticked"));
        window.press("enter", cx);
    });
    step(window, &shell, cx, |window, cx| {
        assert!(window.try_find("form-title").is_some());
        window.press("escape", cx);
    });
    assert_eq!(drafts(), "");
    // From a row's menu that document is ticked; another is added, with addresses and a subject.
    let file = shell.read_with(cx, |shell, _| shell.model().view().documents[1].file.clone());
    step(window, &shell, cx, |window, cx| window.dispatch_action(ask_row("document", &file, "mail"), cx));
    step(window, &shell, cx, |window, cx| {
        assert_eq!(window.find("mail-doc-1").label(), Some("b.txt · ticked"));
        window.click("mail-doc-0", cx);
    });
    step(window, &shell, cx, |window, cx| {
        window.input("anna@example.com; nikos@example.com", cx);
        window.click("form-extra", cx);
        window.input("Τα έγγραφα", cx);
        window.press("enter", cx);
    });
    step(window, &shell, cx, |window, _| assert!(window.try_find("form-title").is_none()));
    let made = drafts();
    for part in ["a.txt", "b.txt", "anna@example.com", "nikos@example.com", "Τα έγγραφα"] {
        assert!(made.contains(part), "{part}: {made}");
    }
}

// The sixteenth slice: older attachments proposed for History.

#[gpui_kit::test]
fn the_review_of_older_attachments_moves_the_ticked_to_history_and_settles_the_others(cx: &mut TestAppContext) {
    let bench = Bench::new("review");
    // The stand-in's second message gets a copy of the first one's offer, and another plan of the same name.
    let mail = bench.base.join("mail/fake-mail.cjs");
    let script = std::fs::read_to_string(&mail).unwrap();
    let plain = r#"hasAttachments: false, body: "Συμφωνώ.", attachments: []"#;
    assert!(script.contains(plain));
    std::fs::write(&mail, script.replace(plain, r#"hasAttachments: true, body: "Συμφωνώ.", attachments: [{ id: "a3", name: "offer.pdf", size: 5, contentType: "application/pdf", kind: "file" }, { id: "a4", name: "plan.xlsx", size: 9, contentType: "application/xlsx", kind: "file" }]"#)).unwrap();
    bench.run(&["init"]);
    let node = bench.node("/", "Case", "project");
    bench.run(&["email", "add", &format!("@{node}"), "m1"]);
    bench.run(&["email", "add", &format!("@{node}"), "m2"]);
    let (window, shell) = open(&bench, cx);
    settle(window, &shell, cx);
    step(window, &shell, cx, |window, cx| window.click(format!("node-{node}"), cx));
    step(window, &shell, cx, |window, cx| window.click("tab-attachments", cx));
    let proposals = shell.read_with(cx, |shell, _| shell.model().view().attachment_proposals.clone());
    assert_eq!(proposals.len(), 2, "{proposals:?}");
    let archived = || bench.run(&["attachment", "list", &format!("@{node}")]).as_array().unwrap().iter().filter(|row| row["archived"] == true).count();
    let proposed = || bench.run(&["attachment", "review", &format!("@{node}")])["proposals"].as_array().unwrap().len();
    step(window, &shell, cx, |window, cx| {
        assert_eq!(window.find("attachments-review").label(), Some("Review Old Versions (2)…"));
        window.click("attachments-review", cx);
    });
    step(window, &shell, cx, |window, cx| {
        // Both are the tool's own (a copy, and an earlier version in the same conversation): ticked to begin with.
        assert_eq!(window.find("form-title").label(), Some("Move 2 older attachment(s) to History?"));
        assert_eq!(window.find("form-yes").label(), Some("Move to History"));
        assert!(window.find("review-row-0").label().is_some_and(|label| label.ends_with("· ticked")));
        window.click("review-none", cx);
    });
    step(window, &shell, cx, |window, cx| {
        assert_eq!(window.find("form-title").label(), Some("Move 0 older attachment(s) to History?"));
        assert_eq!(window.find("form-yes").label(), Some("Done"));
        // Nothing ticked and nothing settled: Return does nothing.
        window.press("enter", cx);
    });
    step(window, &shell, cx, |window, cx| {
        assert!(window.try_find("form-title").is_some());
        window.click("review-tick-0", cx);
        window.click("review-settle", cx);
    });
    step(window, &shell, cx, |window, cx| {
        assert_eq!(window.find("form-title").label(), Some("Move 1 older attachment(s) to History?"));
        window.press("enter", cx);
    });
    step(window, &shell, cx, |window, _| assert!(window.try_find("form-title").is_none() && window.try_find("attachments-review").is_none()));
    // One went to History; the other is recorded as current and is not proposed again.
    assert_eq!((archived(), proposed()), (1, 0));
}

#[gpui_kit::test]
fn a_weak_proposal_starts_unticked_and_done_settles_all_without_moving_any(cx: &mut TestAppContext) {
    let bench = Bench::new("review-weak");
    let mail = bench.base.join("mail/fake-mail.cjs");
    let script = std::fs::read_to_string(&mail).unwrap();
    // The first message gets a plan with a version ending; the second, a copy of the offer and the next version.
    let (first, second) = (r#"{ id: "a2", name: "plan.xlsx", size: 4,"#, r#"hasAttachments: false, body: "Συμφωνώ.", attachments: []"#);
    assert!(script.contains(first) && script.contains(second));
    std::fs::write(&mail, script.replace(first, r#"{ id: "a2", name: "plan v1.xlsx", size: 4,"#).replace(second, r#"hasAttachments: true, body: "Συμφωνώ.", attachments: [{ id: "a3", name: "offer.pdf", size: 5, contentType: "application/pdf", kind: "file" }, { id: "a4", name: "plan v2.xlsx", size: 9, contentType: "application/xlsx", kind: "file" }]"#)).unwrap();
    bench.run(&["init"]);
    let node = bench.node("/", "Case", "project");
    bench.run(&["email", "add", &format!("@{node}"), "m1"]);
    bench.run(&["email", "add", &format!("@{node}"), "m2"]);
    let (window, shell) = open(&bench, cx);
    settle(window, &shell, cx);
    step(window, &shell, cx, |window, cx| window.click(format!("node-{node}"), cx));
    step(window, &shell, cx, |window, cx| window.click("tab-attachments", cx));
    let proposals = shell.read_with(cx, |shell, _| shell.model().view().attachment_proposals.clone());
    assert_eq!(proposals.iter().map(|one| one.strong).filter(|strong| *strong).count(), 1, "{proposals:?}");
    assert_eq!(proposals.len(), 2, "{proposals:?}");
    let weak = proposals.iter().position(|one| !one.strong).unwrap();
    step(window, &shell, cx, |window, cx| window.click("attachments-review", cx));
    step(window, &shell, cx, |window, cx| {
        // Only what the tool stands behind is ticked.
        assert_eq!(window.find("form-title").label(), Some("Move 1 older attachment(s) to History?"));
        assert!(window.find(gpui_kit::SharedString::from(format!("review-row-{weak}"))).label().is_some_and(|label| label.ends_with("not ticked")));
        window.click("review-all", cx);
    });
    step(window, &shell, cx, |window, cx| {
        assert_eq!(window.find("form-title").label(), Some("Move 2 older attachment(s) to History?"));
        window.click("review-none", cx);
        window.click("review-settle", cx);
    });
    step(window, &shell, cx, |window, cx| {
        assert_eq!(window.find("form-yes").label(), Some("Done"));
        window.press("enter", cx);
    });
    step(window, &shell, cx, |window, _| assert!(window.try_find("form-title").is_none()));
    // Nothing went to History, and nothing is proposed again.
    let archived = bench.run(&["attachment", "list", &format!("@{node}")]).as_array().unwrap().iter().filter(|row| row["archived"] == true).count();
    let proposed = bench.run(&["attachment", "review", &format!("@{node}")])["proposals"].as_array().unwrap().len();
    assert_eq!((archived, proposed), (0, 0));
}

// The seventeenth slice: a node's folder in the mailbox.

#[gpui_kit::test]
fn a_nodes_mailbox_folder_is_chosen_from_the_mailboxs_folders_shown_and_cleared(cx: &mut TestAppContext) {
    let bench = Bench::new("mailbox-folder");
    bench.run(&["init"]);
    let node = bench.node("/", "Case", "project");
    let (window, shell) = open(&bench, cx);
    settle(window, &shell, cx);
    let go = |cx: &mut TestAppContext| {
        cx.run_until_parked();
        settle(window, &shell, cx);
    };
    let folder = || bench.run(&["node", "show", &format!("@{node}")])["mailboxFolder"].as_str().map(str::to_string);
    step(window, &shell, cx, |window, cx| window.click(format!("node-{node}"), cx));
    step(window, &shell, cx, |window, cx| {
        assert_eq!(window.find("mail-menu").label(), Some("Mail never updated"));
        window.dispatch_action(ask_node(&node, "mailbox"), cx);
    });
    go(cx);
    step(window, &shell, cx, |window, cx| {
        assert_eq!(window.find("form-title").label(), Some("Mailbox folder of this node"));
        assert_eq!(window.find("mailbox-count").label(), Some("6 of 6 folders"));
        // Nothing chosen: Return does nothing.
        window.press("enter", cx);
    });
    step(window, &shell, cx, |window, cx| {
        assert!(window.try_find("form-title").is_some());
        // Words of the path, whatever their case and accents; Return picks the only match, and the next one chooses it.
        // The filter has the keys from the start.
        window.input("archive προταση", cx);
    });
    step(window, &shell, cx, |window, cx| {
        assert_eq!(window.find("mailbox-count").label(), Some("1 of 6 folders"));
        assert_eq!(window.find("mailbox-row-0").label(), Some("Archive/Πρόταση"));
        window.press("enter", cx);
    });
    step(window, &shell, cx, |window, cx| {
        assert_eq!(window.find("mailbox-row-0").label(), Some("Archive/Πρόταση · chosen"));
        window.press("enter", cx);
    });
    go(cx);
    step(window, &shell, cx, |window, cx| {
        assert!(window.try_find("form-title").is_none());
        assert_eq!(window.find("mail-menu").label(), Some("Πρόταση · never updated"));
        window.dispatch_action(ask_node(&node, "mailbox-show"), cx);
    });
    go(cx);
    assert_eq!(folder().as_deref(), Some("Archive/Πρόταση"));
    assert!(std::fs::read_to_string(bench.base.join("mail/calls.log")).unwrap_or_default().contains("opened folder Archive/Πρόταση"));
    // Another one by a click; then cleared.
    step(window, &shell, cx, |window, cx| window.dispatch_action(ask_node(&node, "mailbox"), cx));
    go(cx);
    step(window, &shell, cx, |window, cx| {
        assert_eq!(window.find("mailbox-now").label(), Some("Now: Archive/Πρόταση"));
        // The one it has is chosen to begin with, and Return on it does nothing.
        assert_eq!(window.find("mailbox-row-3").label(), Some("Archive/Πρόταση · chosen"));
        window.press("enter", cx);
    });
    step(window, &shell, cx, |window, cx| {
        assert!(window.try_find("form-title").is_some());
        window.click("mailbox-row-1", cx);
    });
    step(window, &shell, cx, |window, cx| window.click("form-yes", cx));
    go(cx);
    assert_eq!(folder().as_deref(), Some("Inbox/Project X"));
    step(window, &shell, cx, |window, cx| window.dispatch_action(ask_node(&node, "mailbox"), cx));
    go(cx);
    step(window, &shell, cx, |window, cx| window.click("mailbox-clear", cx));
    go(cx);
    step(window, &shell, cx, |window, cx| {
        assert!(window.try_find("form-title").is_none());
        assert_eq!(window.find("mail-menu").label(), Some("Mail never updated"));
        // The date of the last update of the node's mail.
        window.dispatch_action(ask_node(&node, "mail-checked"), cx);
    });
    go(cx);
    assert_eq!(folder(), None);
    step(window, &shell, cx, |window, _| assert!(window.find("mail-menu").label().is_some_and(|label| label.starts_with("Mail updated "))));
}

#[gpui_kit::test]
fn a_mailbox_that_cannot_be_read_is_said_in_the_sheet_and_escape_closes_it(cx: &mut TestAppContext) {
    let bench = Bench::new("mailbox-unread");
    let mail = bench.base.join("mail/fake-mail.cjs");
    let script = std::fs::read_to_string(&mail).unwrap();
    let listing = r#"if (group === "folders" && command === "list") {"#;
    assert!(script.contains(listing));
    std::fs::write(&mail, script.replace(listing, &format!("{listing}\n  console.error(\"the mailbox is away\"); process.exit(1);"))).unwrap();
    bench.run(&["init"]);
    let node = bench.node("/", "Case", "project");
    let (window, shell) = open(&bench, cx);
    settle(window, &shell, cx);
    step(window, &shell, cx, |window, cx| window.click(format!("node-{node}"), cx));
    step(window, &shell, cx, |window, cx| window.dispatch_action(ask_node(&node, "mailbox"), cx));
    cx.run_until_parked();
    settle(window, &shell, cx);
    step(window, &shell, cx, |window, cx| {
        assert!(window.find("mailbox-problem").label().is_some_and(|label| label.contains("the mailbox is away")), "{:?}", window.find("mailbox-problem").label());
        window.press("enter", cx);
    });
    step(window, &shell, cx, |window, cx| {
        assert!(window.try_find("form-title").is_some());
        window.press("escape", cx);
    });
    step(window, &shell, cx, |window, _| assert!(window.try_find("form-title").is_none()));
}

#[path = "parts/mail.rs"]
mod mail;
#[path = "parts/furniture.rs"]
mod furniture;
#[path = "parts/addemails.rs"]
mod addemails;
#[path = "parts/assistant.rs"]
mod assistant;
#[path = "parts/files.rs"]
mod files;
#[path = "parts/mailtabs.rs"]
mod mailtabs;
#[path = "parts/menus.rs"]
mod menus;
#[path = "parts/pages.rs"]
mod pages;
#[path = "parts/remembered.rs"]
mod remembered;
#[path = "parts/smalls.rs"]
mod smalls;
#[path = "parts/sweep.rs"]
mod sweep;
