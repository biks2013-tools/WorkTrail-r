//! What the application is made of when it starts: the engine, the preferences, the desk, the assistant's stand-in.

use crate::engine::EngineCommands;
use std::path::PathBuf;
use std::sync::Arc;
use worktrail::Engine;
use worktrail_view::assistant::talks::{Agent, Clock, Talks};
use worktrail_view::assistant::{AssistantCatalog, AssistantChoice, ModelTest, Transport};
use serde_json::Value;
use worktrail_view::commands::{Call, Commands};
use worktrail_view::desk::Desk;
use worktrail_view::memory::{FileStore, Store};

/// The assistant as far as the settings go: its providers, a model's test and the chosen model, each through the
/// tool's `assistant …` commands. Its program for conversations is phase 8: until then nothing is started.
pub struct CommandAgent {
    pub commands: Arc<dyn Commands>,
}

const NOT_YET: &str = "The assistant is not part of this build yet (plan 001, phase 8).";

impl CommandAgent {
    fn ask(&self, words: &[&str]) -> Result<Value, String> {
        self.commands.run(&Call::new(words)).map_err(|error| error.message)
    }
}

impl Agent for CommandAgent {
    fn choice(&self) -> Result<Option<AssistantChoice>, String> {
        let shown = self.ask(&["config", "show"])?;
        let value = |end: &str| shown.get("settings").and_then(Value::as_array).into_iter().flatten().find(|setting| setting.get("key").and_then(Value::as_str).is_some_and(|key| key.ends_with(end))).and_then(|setting| setting.get("value").and_then(Value::as_str)).map(str::to_string);
        Ok(value("_AGENT_LLM_PROVIDER").zip(value("_AGENT_LLM_MODEL")).map(|(provider, model)| AssistantChoice::new(provider, model)))
    }
    fn start(&self, _generation: u64) -> Result<Arc<dyn Transport>, String> {
        Err(NOT_YET.to_string())
    }
    /// `assistant providers` lists every provider with the number of its models; the models themselves come with
    /// one provider at a time. They are asked only for a provider that is set up and has any: the assistant's
    /// program lists the models of every provider it knows, set up or not, each asking costs one run of it, and a
    /// model of a provider that is not set up can be neither tried nor used.
    fn catalog(&self) -> Result<AssistantCatalog, String> {
        let mut listed = self.ask(&["assistant", "providers"])?;
        for provider in listed.get_mut("providers").and_then(Value::as_array_mut).into_iter().flatten() {
            let id = provider.get("id").and_then(Value::as_str).unwrap_or_default().to_string();
            let set_up = provider.get("configured").and_then(Value::as_bool) == Some(true);
            let models = if set_up && provider.get("models").and_then(Value::as_u64).unwrap_or(0) > 0 { self.ask(&["assistant", "providers", &id])?.get("models").cloned().unwrap_or(Value::Array(Vec::new())) } else { Value::Array(Vec::new()) };
            if let Some(provider) = provider.as_object_mut() {
                provider.insert("models".to_string(), models);
            }
        }
        serde_json::from_value(listed).map_err(|error| format!("The answer of \"assistant providers\" could not be read: {error}"))
    }
    fn test(&self, provider: &str, model: &str) -> ModelTest {
        match self.ask(&["assistant", "test", provider, model]) {
            Ok(answer) => serde_json::from_value(answer).unwrap_or_else(|error| ModelTest { ok: false, message: format!("The answer of \"assistant test\" could not be read: {error}"), ms: 0 }),
            Err(message) => ModelTest { ok: false, message, ms: 0 },
        }
    }
    fn store(&self, choice: &AssistantChoice) -> Result<(), String> {
        self.ask(&["assistant", "use", &choice.provider, &choice.model]).map(|_| ())
    }
    fn extract(&self, _path: &str) -> Result<String, String> {
        Err(NOT_YET.to_string())
    }
}

pub struct SystemClock;

impl Clock for SystemClock {
    fn now(&self) -> jiff::Timestamp {
        jiff::Timestamp::now()
    }
    fn id(&self) -> String {
        format!("ask-{}", jiff::Timestamp::now().as_nanosecond())
    }
}

pub struct Started {
    pub desk: Arc<Desk>,
    pub home: String,
    /// The application's preferences, for what is the whole application's (the hot keys).
    pub store: Arc<dyn Store>,
    /// The tool's commands, for what no window's model does (the settings).
    pub commands: Arc<dyn worktrail_view::commands::Commands>,
}

/// The preferences of the application (what is open or closed, Show Hidden, hot keys): one file in the tool's own
/// folder, beside its caches. Never in the tree.
pub fn preferences_file(home: &str) -> PathBuf {
    PathBuf::from(home).join(".tool-agents").join("worktrail").join("app-preferences.json")
}

pub fn start(engine: Engine, arguments: &[String]) -> Result<Started, String> {
    start_with(engine, arguments, None)
}

/// `agent`: the assistant's program, when it is not the one of the settings (a test's stand-in).
pub fn start_with(engine: Engine, arguments: &[String], agent: Option<Arc<dyn Agent>>) -> Result<Started, String> {
    let home = engine.home_dir.clone();
    let file = preferences_file(&home);
    if let Some(folder) = file.parent().filter(|folder| !folder.exists()) {
        // The tool's folder holds settings and keys: for the user alone, as the command line makes it.
        let mut builder = std::fs::DirBuilder::new();
        builder.recursive(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt;
            builder.mode(0o700);
        }
        builder.create(folder).map_err(|error| format!("{}: {error}", folder.display()))?;
    }
    let store: Arc<dyn Store> = Arc::new(FileStore::open(&file).map_err(|error| format!("{}: {error:?}", file.display()))?);
    let commands: Arc<dyn Commands> = Arc::new(EngineCommands { engine });
    // The prompts sent before, for ↑ and ↓ in the assistant's input.
    let sent = store.list(worktrail_view::assistant::talks::HISTORY_KEY).unwrap_or_default();
    let agent: Arc<dyn Agent> = match agent {
        Some(agent) => agent,
        None => Arc::new(CommandAgent { commands: commands.clone() }),
    };
    let talks = Arc::new(Talks::new(agent, Arc::new(SystemClock), sent));
    let desk = Desk::new(commands.clone(), store.clone(), talks, arguments);
    Ok(Started { desk, home, store, commands })
}
