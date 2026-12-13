//! A tree in a temporary folder and the real commands on it, run in process through the command line's library.
//! Nothing here reads the user's home, settings or data: the home is a temporary folder too, and the environment
//! given to the commands holds only what is written below.
#![allow(dead_code)]

use serde_json::Value;
use std::path::PathBuf;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};
use worktrail::{Engine, Given, Input};
use worktrail_view::commands::{Call, Commands, Error, Step};

static NEXT: AtomicUsize = AtomicUsize::new(0);

pub struct Bench {
    pub base: PathBuf,
    pub root: String,
    pub home: String,
    engine: Engine,
    /// Every call made, by its arguments: what the view asked of the tool.
    pub calls: Mutex<Vec<Vec<String>>>,
    /// Commands (by their first words) that fail with this message, for the tests of what a failure does.
    pub failing: Mutex<Vec<(String, String)>>,
    hooks: Mutex<Vec<(String, Hook)>>,
}

impl Bench {
    /// A fresh folder with an empty home and an empty folder for the tree (not initialised).
    pub fn bare(name: &str) -> Bench {
        let base = std::env::temp_dir().join(format!("worktrail-view-{}-{}-{name}", std::process::id(), NEXT.fetch_add(1, Ordering::SeqCst)));
        let _ = std::fs::remove_dir_all(&base);
        let base = { std::fs::create_dir_all(&base).unwrap(); base.canonicalize().unwrap() };
        let root = base.join("tree");
        let home = base.join("home");
        std::fs::create_dir_all(&root).unwrap();
        std::fs::create_dir_all(&home).unwrap();
        let text = |path: &PathBuf| path.to_string_lossy().into_owned();
        // The stand-in mail command (upstream's own, of its tests), with its own mailbox beside it.
        let mail = base.join("mail");
        std::fs::create_dir_all(&mail).unwrap();
        let stand_in = mail.join("fake-mail.cjs");
        std::fs::copy(concat!(env!("CARGO_MANIFEST_DIR"), "/../../test_scripts/fake-mail.cjs"), &stand_in).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&stand_in, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        let engine = Engine { env: vec![("WORKTRAIL_ROOT".to_string(), text(&root)), ("WORKTRAIL_MAIL_COMMAND".to_string(), text(&stand_in))], home_dir: text(&home), cwd: text(&base), program: None };
        Bench { root: text(&root), home: text(&home), base, engine, calls: Mutex::new(Vec::new()), failing: Mutex::new(Vec::new()), hooks: Mutex::new(Vec::new()) }
    }

    /// With no folder set for the tree at all.
    pub fn rootless(name: &str) -> Bench {
        let mut bench = Bench::bare(name);
        bench.engine.env.retain(|(name, _)| name != "WORKTRAIL_ROOT");
        bench
    }

    /// An initialised tree and a meetings folder with one recording in it, as the recorder leaves one.
    pub fn with_meetings(name: &str) -> Bench {
        let mut bench = Bench::bare(name);
        let folder = bench.base.join("meetings").join("recording-2026-11-10-10-00");
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("recording-2026-11-10-10-00.transcript.txt"), "Speaker 1: we agreed on the budget\n").unwrap();
        std::fs::write(folder.join("recording-2026-11-10-10-00.mic.m4a"), "").unwrap();
        bench.engine.env.push(("WORKTRAIL_MEETINGS_DIR".to_string(), bench.base.join("meetings").to_string_lossy().into_owned()));
        bench.ok(&["init"]);
        bench
    }

    /// The same with the tree initialised.
    pub fn new(name: &str) -> Bench {
        let bench = Bench::bare(name);
        bench.ok(&["init"]);
        bench
    }

    pub fn ok(&self, arguments: &[&str]) -> Value {
        self.engine.json(&arguments.iter().map(|one| one.to_string()).collect::<Vec<_>>(), &Given::default()).unwrap_or_else(|error| panic!("{arguments:?}: {}", error.message))
    }

    /// Adds a node and gives its id.
    pub fn node(&self, parent: &str, title: &str, kind: &str) -> String {
        self.ok(&["node", "add", parent, title, "--kind", kind])["id"].as_str().unwrap().to_string()
    }

    pub fn asked(&self) -> Vec<String> {
        self.calls.lock().unwrap().iter().map(|call| call.join(" ")).collect()
    }

    pub fn forget(&self) {
        self.calls.lock().unwrap().clear();
    }

    /// Once, when a command that starts with these words is asked: what a test does in the middle of it. An
    /// answer given by the hook is the command's answer; None lets the real command run.
    pub fn during(&self, command: &str, hook: Hook) {
        self.hooks.lock().unwrap().push((command.to_string(), hook));
    }

    pub fn fail(&self, command: &str, message: &str) {
        self.failing.lock().unwrap().push((command.to_string(), message.to_string()));
    }
}

pub type Hook = Box<dyn FnOnce(&Bench, &Call) -> Option<Result<Value, Error>> + Send>;

impl Commands for Bench {
    fn run(&self, call: &Call) -> Result<Value, Error> {
        self.calls.lock().unwrap().push(call.arguments.clone());
        let line = call.arguments.join(" ");
        // A hook is taken out before it runs, so what it asks of the tool itself is an ordinary call.
        let hook = {
            let mut hooks = self.hooks.lock().unwrap();
            hooks.iter().position(|(command, _)| line.starts_with(command.as_str())).map(|at| hooks.remove(at).1)
        };
        if let Some(Some(answer)) = hook.map(|hook| hook(self, call)) {
            return answer;
        }
        if let Some((_, message)) = self.failing.lock().unwrap().iter().find(|(command, _)| line.starts_with(command.as_str())) {
            return Err(Error::new("invalid", message.clone()));
        }
        let told = call.told.clone().map(|told| -> worktrail::Progress { std::sync::Arc::new(move |step: &str, done: usize, total: usize| told(Step { step: step.to_string(), done, total })) });
        let given = Given { input: call.input.as_deref().map_or(Input::Nothing, Input::Text), progress: told };
        self.engine.json(&call.arguments, &given)
    }
}

impl Drop for Bench {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.base);
    }
}

// Stand-ins for what the assistant's conversations need: no program is started.

use jiff::Timestamp;
use worktrail_view::assistant::talks::{Agent, Clock};
use worktrail_view::assistant::{AssistantCatalog, AssistantChoice, ModelTest, Transport};

/// Records every line sent to the agent.
#[derive(Default)]
pub struct Wire {
    pub sent: Mutex<Vec<Value>>,
    pub stopped: Mutex<usize>,
}

impl Wire {
    pub fn take(&self) -> Vec<Value> {
        std::mem::take(&mut self.sent.lock().unwrap())
    }

    pub fn kinds(&self) -> Vec<String> {
        self.sent.lock().unwrap().iter().map(|line| line["type"].as_str().unwrap_or("").to_string()).collect()
    }
}

impl Transport for Wire {
    fn send(&self, line: &str) -> Result<(), String> {
        self.sent.lock().unwrap().push(serde_json::from_str(line).map_err(|error| error.to_string())?);
        Ok(())
    }

    fn stop(&self) {
        *self.stopped.lock().unwrap() += 1;
    }
}

pub struct FakeAgent {
    pub choice: Mutex<Result<Option<AssistantChoice>, String>>,
    /// The wire of each start, in order.
    pub wires: Mutex<Vec<std::sync::Arc<Wire>>>,
    pub stored: Mutex<Vec<AssistantChoice>>,
    pub extracted: Mutex<Vec<String>>,
    /// The generation of each start: the lines of a program are given with its own.
    pub generations: Mutex<Vec<u64>>,
}

impl FakeAgent {
    pub fn new() -> FakeAgent {
        FakeAgent { choice: Mutex::new(Ok(Some(AssistantChoice::new("anthropic", "claude")))), wires: Mutex::new(Vec::new()), stored: Mutex::new(Vec::new()), extracted: Mutex::new(Vec::new()), generations: Mutex::new(Vec::new()) }
    }

    pub fn starts(&self) -> usize {
        self.wires.lock().unwrap().len()
    }

    pub fn generation(&self) -> u64 {
        *self.generations.lock().unwrap().last().expect("the agent was started")
    }

    pub fn wire(&self) -> std::sync::Arc<Wire> {
        self.wires.lock().unwrap().last().expect("the agent was started").clone()
    }
}

impl Agent for FakeAgent {
    fn choice(&self) -> Result<Option<AssistantChoice>, String> {
        self.choice.lock().unwrap().clone()
    }

    fn start(&self, generation: u64) -> Result<std::sync::Arc<dyn Transport>, String> {
        self.generations.lock().unwrap().push(generation);
        let wire = std::sync::Arc::new(Wire::default());
        self.wires.lock().unwrap().push(wire.clone());
        Ok(wire)
    }

    fn catalog(&self) -> Result<AssistantCatalog, String> {
        Err("no catalog in a test".to_string())
    }

    fn test(&self, _provider: &str, _model: &str) -> ModelTest {
        ModelTest { ok: true, message: "ok".to_string(), ms: 1 }
    }

    fn store(&self, choice: &AssistantChoice) -> Result<(), String> {
        self.stored.lock().unwrap().push(choice.clone());
        *self.choice.lock().unwrap() = Ok(Some(choice.clone()));
        Ok(())
    }

    fn extract(&self, path: &str) -> Result<String, String> {
        self.extracted.lock().unwrap().push(path.to_string());
        if path.ends_with(".pdf") { Ok("[page 1]\ntext".to_string()) } else { Err("This kind of file cannot be read.".to_string()) }
    }
}

/// A clock a test moves by hand.
pub struct Hand {
    pub seconds: Mutex<i64>,
    next: AtomicUsize,
}

impl Hand {
    pub fn new() -> Hand {
        Hand { seconds: Mutex::new(1_800_000_000), next: AtomicUsize::new(0) }
    }

    pub fn forward(&self, seconds: i64) {
        *self.seconds.lock().unwrap() += seconds;
    }
}

impl Clock for Hand {
    fn now(&self) -> Timestamp {
        Timestamp::from_second(*self.seconds.lock().unwrap()).unwrap()
    }

    fn id(&self) -> String {
        format!("ask-{}", self.next.fetch_add(1, Ordering::SeqCst) + 1)
    }
}

use worktrail_view::assistant::talks::Talks;
use worktrail_view::desk::Desk;
use worktrail_view::memory::MemoryStore;

/// An application on a bench: its desk, its preferences in memory, a stand-in agent.
pub struct App {
    pub bench: std::sync::Arc<Bench>,
    pub store: std::sync::Arc<MemoryStore>,
    pub agent: std::sync::Arc<FakeAgent>,
    pub desk: std::sync::Arc<Desk>,
}

pub fn app(bench: Bench, arguments: &[&str]) -> App {
    let bench = std::sync::Arc::new(bench);
    let store = std::sync::Arc::new(MemoryStore::new());
    let agent = std::sync::Arc::new(FakeAgent::new());
    let talks = std::sync::Arc::new(Talks::new(agent.clone(), std::sync::Arc::new(Hand::new()), Vec::new()));
    let arguments: Vec<String> = arguments.iter().map(|one| one.to_string()).collect();
    let desk = Desk::new(bench.clone(), store.clone(), talks, &arguments);
    App { bench, store, agent, desk }
}

use worktrail_view::memory::{Store, StoredValue};

pub fn flag_of(store: &MemoryStore, key: &str) -> bool {
    store.get(key) == Some(StoredValue::Flag(true))
}

pub fn text_of(store: &MemoryStore, key: &str) -> Option<String> {
    match store.get(key) {
        Some(StoredValue::Text(text)) => Some(text),
        _ => None,
    }
}

pub fn list_of(store: &MemoryStore, key: &str) -> Vec<String> {
    store.list(key).unwrap_or_default()
}

pub fn put_list(store: &MemoryStore, key: &str, values: &[&str]) {
    store.put(key, StoredValue::List(values.iter().map(|one| one.to_string()).collect())).unwrap();
}
