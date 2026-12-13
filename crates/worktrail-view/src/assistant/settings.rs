//! Port of app/Sources/WorktreeKit/Assistant.swift: `AssistantChoice`, `AssistantSettings`, `AssistantCatalog`,
//! `ModelTest`.
//!
//! The settings are given as maps by the caller (the shell's environment and the tool's `.env`): nothing here
//! reads a file. The names of the app's own settings start with a prefix the caller gives (`WORKTREE_` in the
//! Swift, `WORKTRAIL_` in the port); the providers' variables keep their vendor names.

use std::collections::BTreeMap;
use std::fmt;

use serde::Deserialize;

/// A setting that is missing or wrong; its message names the variable.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConfigError {
    pub message: String,
}

impl fmt::Display for ConfigError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for ConfigError {}

/// The assistant's model: a provider of the agent's catalog and one of its models.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct AssistantChoice {
    pub provider: String,
    pub model: String,
}

impl AssistantChoice {
    pub fn new(provider: impl Into<String>, model: impl Into<String>) -> Self {
        Self {
            provider: provider.into(),
            model: model.into(),
        }
    }
}

/// What the app needs to run the assistant (the pi-durable agent in `agent/`). No setting has a default.
#[derive(Clone, PartialEq, Eq)]
pub struct AssistantSettings {
    /// The prefix of the app's own settings (`WORKTRAIL_`).
    pub prefix: String,
    /// The built agent entry point (agent/dist/src/main.js).
    pub agent: String,
    /// What the helper process runs with: the app's environment, over it the tool's `.env` (the provider keys
    /// are there), and where the agent keeps its conversations and finds the CLI.
    pub environment: BTreeMap<String, String>,
}

/// Names the variables of the environment and not their values: the provider keys are among them.
impl fmt::Debug for AssistantSettings {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("AssistantSettings")
            .field("prefix", &self.prefix)
            .field("agent", &self.agent)
            .field("environment", &self.environment.keys().collect::<Vec<_>>())
            .finish()
    }
}

impl AssistantSettings {
    /// `<prefix>APP_AGENT`
    pub fn agent_key(prefix: &str) -> String {
        format!("{prefix}APP_AGENT")
    }
    /// `<prefix>AGENT_LLM_PROVIDER`
    pub fn provider_key(prefix: &str) -> String {
        format!("{prefix}AGENT_LLM_PROVIDER")
    }
    /// `<prefix>AGENT_LLM_MODEL`
    pub fn model_key(prefix: &str) -> String {
        format!("{prefix}AGENT_LLM_MODEL")
    }
    /// `<prefix>AGENT_HOME`
    pub fn home_key(prefix: &str) -> String {
        format!("{prefix}AGENT_HOME")
    }
    /// `<prefix>AGENT_CLI`
    pub fn cli_key(prefix: &str) -> String {
        format!("{prefix}AGENT_CLI")
    }

    /// The chosen model, when both settings are there and not empty.
    pub fn choice(&self) -> Option<AssistantChoice> {
        let provider = self
            .environment
            .get(&Self::provider_key(&self.prefix))
            .filter(|v| !v.is_empty())?;
        let model = self
            .environment
            .get(&Self::model_key(&self.prefix))
            .filter(|v| !v.is_empty())?;
        Some(AssistantChoice::new(provider.clone(), model.clone()))
    }

    /// The settings from the shell's environment (`shell`) and, over it, the values of the tool's `.env`
    /// (`file`, empty when there is no file), whose path is `env_file`. `cli` is the built CLI (`AppConfig.cli`).
    /// `exists` says whether a file is there (the Swift asks `FileManager`).
    pub fn load(
        prefix: &str,
        cli: &str,
        shell: &BTreeMap<String, String>,
        file: &BTreeMap<String, String>,
        env_file: &str,
        exists: impl Fn(&str) -> bool,
    ) -> Result<AssistantSettings, ConfigError> {
        let agent_key = Self::agent_key(prefix);
        let mut values = shell.clone();
        for (key, value) in file {
            values.insert(key.clone(), value.clone());
        }
        // `.whitespaces`: spaces and tabs, not line ends.
        let agent = values
            .get(&agent_key)
            .map(|v| v.trim_matches(is_horizontal_space).to_string())
            .filter(|v| !v.is_empty())
            .ok_or_else(|| ConfigError {
                message: format!(
                    "{agent_key} is not set. Set it to the absolute path of the built assistant (agent/dist/src/main.js) in {env_file}."
                ),
            })?;
        if !(agent.starts_with('/') && exists(&agent)) {
            return Err(ConfigError {
                message: format!(
                    "{agent_key} points to {agent}, which does not exist. Build the assistant: cd agent && npm install && npm run build."
                ),
            });
        }
        let folder = match env_file.rfind('/') {
            Some(0) => "/",
            Some(index) => &env_file[..index],
            None => ".",
        };
        let home = if folder.ends_with('/') {
            format!("{folder}agent")
        } else {
            format!("{folder}/agent")
        };
        values.insert(Self::home_key(prefix), home);
        values.insert(Self::cli_key(prefix), cli.to_string());
        Ok(AssistantSettings {
            prefix: prefix.to_string(),
            agent,
            environment: values,
        })
    }

    /// What `save` writes into the tool's `.env` (replacing the two lines or adding them) and `store` gives
    /// `config set`: the provider, then the model. Writing the file is `AppConfig`'s.
    pub fn save_pairs(prefix: &str, choice: &AssistantChoice) -> Vec<(String, String)> {
        vec![
            (Self::provider_key(prefix), choice.provider.clone()),
            (Self::model_key(prefix), choice.model.clone()),
        ]
    }
}

/// `CharacterSet.whitespaces`: the tab and the space separators (white space that is not a line end).
fn is_horizontal_space(c: char) -> bool {
    c.is_whitespace()
        && !matches!(
            c,
            '\n' | '\r' | '\u{0B}' | '\u{0C}' | '\u{85}' | '\u{2028}' | '\u{2029}'
        )
}

/// `main.js catalog`
#[derive(Clone, Debug, PartialEq, Eq, Hash, Deserialize)]
pub struct AssistantCatalog {
    pub providers: Vec<CatalogProvider>,
}

/// A model of a provider (`AssistantCatalog.Model`).
#[derive(Clone, Debug, PartialEq, Eq, Hash, Deserialize)]
pub struct CatalogModel {
    pub id: String,
    pub name: String,
}

/// A setting of a provider: an environment variable under its vendor name (`AssistantCatalog.Field`).
#[derive(Clone, Debug, PartialEq, Eq, Hash, Deserialize)]
pub struct CatalogField {
    pub key: String,
    pub label: String,
    pub secret: bool,
    pub required: bool,
    pub hint: Option<String>,
}

impl CatalogField {
    pub fn id(&self) -> &str {
        &self.key
    }
}

/// `AssistantCatalog.Provider`
#[derive(Clone, Debug, PartialEq, Eq, Hash, Deserialize)]
pub struct CatalogProvider {
    pub id: String,
    pub name: String,
    /// "standard" (the eight every tool supports), "more" (others that can be set up here), "other".
    pub group: String,
    /// Its key or address is there.
    pub configured: bool,
    /// Why it has no models although it is set up (a local server that does not answer).
    pub problem: Option<String>,
    pub note: Option<String>,
    pub fields: Vec<CatalogField>,
    pub models: Vec<CatalogModel>,
}

/// `main.js test <provider> <model>`
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct ModelTest {
    pub ok: bool,
    pub message: String,
    pub ms: i64,
}

impl ModelTest {
    pub fn new(ok: bool, message: impl Into<String>, ms: i64) -> Self {
        Self {
            ok,
            message: message.into(),
            ms,
        }
    }
}
