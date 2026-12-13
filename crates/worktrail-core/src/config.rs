//! Port of src/config.ts.
//!
//! Settings, lowest to highest priority: shell environment, `~/.tool-agents/worktrail/.env`, `./.env`,
//! command-line flags. There are no defaults: a setting that a command needs and nobody gave raises a `config`
//! error.

use crate::brand;
use crate::errors::{Error, Result};
use crate::paths::{exists, join};
use crate::text::js_trim;
use std::collections::BTreeMap;

pub const TOOL_NAME: &str = brand::CONFIG_FOLDER;

/// Values of --root, --meetings-dir, --mail-command.
#[derive(Debug, Clone, Default)]
pub struct Flags {
    pub root: Option<String>,
    pub meetings_dir: Option<String>,
    pub mail_command: Option<String>,
}

#[derive(Debug, Clone, Default)]
pub struct ConfigInputs {
    pub env: Vec<(String, String)>,
    pub home_dir: String,
    pub cwd: String,
    pub flags: Flags,
}

fn flag_of(name: &str) -> &'static str {
    match name.strip_prefix(brand::ENV_PREFIX) {
        Some("ROOT") => "--root",
        Some("MEETINGS_DIR") => "--meetings-dir",
        Some("MAIL_COMMAND") => "--mail-command",
        _ => "undefined",
    }
}

pub fn read_env_file(path: &str) -> Vec<(String, String)> {
    if !exists(path) {
        return Vec::new();
    }
    parse_env_file(&std::fs::read_to_string(path).unwrap_or_default())
}

pub fn parse_env_file(text: &str) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    for raw in text.split('\n') {
        let line = js_trim(raw.strip_suffix('\r').unwrap_or(raw));
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let Some(eq) = line.find('=') else { continue };
        if eq == 0 {
            continue;
        }
        let mut key = &line[..eq];
        if let Some(rest) = key.strip_prefix("export") {
            let after = rest.trim_start_matches(crate::text::is_js_space);
            if after.len() < rest.len() {
                key = after;
            }
        }
        let key = js_trim(key).to_string();
        let mut value = js_trim(&line[eq + 1..]);
        let quote = value.chars().next();
        if value.len() >= 2 && (quote == Some('"') || quote == Some('\'')) && value.ends_with(quote.unwrap()) {
            value = &value[1..value.len() - 1];
        }
        match out.iter_mut().find(|(k, _)| *k == key) {
            Some(entry) => entry.1 = value.to_string(),
            None => out.push((key, value.to_string())),
        }
    }
    out
}

#[derive(Debug, Clone)]
pub struct Config {
    values: BTreeMap<String, String>,
    /// Where each value came from: "shell", "tool file", "local file" or "flag".
    sources: BTreeMap<String, String>,
    /// What the shell gave, by itself: for the two settings that only a test may give (the web's test addresses).
    shell: BTreeMap<String, String>,
    pub tool_dir: String,
    /// The tool's own settings file: the one `config set` writes.
    pub tool_file: String,
    pub local_file: String,
}

impl Config {
    pub fn new(inputs: ConfigInputs) -> Result<Config> {
        let tool_dir = join(&join(&inputs.home_dir, ".tool-agents"), TOOL_NAME);
        make_private_dir(&tool_dir)?;
        let tool_file = join(&tool_dir, ".env");
        let local_file = join(&inputs.cwd, ".env");
        let mut values = BTreeMap::new();
        let mut sources = BTreeMap::new();
        let mut layer = |pairs: Vec<(String, String)>, source: &str| {
            for (key, value) in pairs {
                values.insert(key.clone(), value);
                sources.insert(key, source.to_string());
            }
        };
        let shell: BTreeMap<String, String> = inputs.env.iter().cloned().collect();
        layer(inputs.env, "shell");
        layer(read_env_file(&tool_file), "tool file");
        layer(read_env_file(&local_file), "local file");
        let flags = [("ROOT", inputs.flags.root), ("MEETINGS_DIR", inputs.flags.meetings_dir), ("MAIL_COMMAND", inputs.flags.mail_command)];
        layer(flags.into_iter().filter_map(|(name, value)| value.map(|v| (brand::env(name), v))).collect(), "flag");
        Ok(Config { values, sources, shell, tool_dir, tool_file, local_file })
    }

    /// A setting as given (trimmed), or nothing when nobody gave it. No default is ever put in its place.
    pub fn value(&self, name: &str) -> Option<String> {
        let value = js_trim(self.values.get(name)?);
        if value.is_empty() { None } else { Some(value.to_string()) }
    }

    /// A variable of the shell's environment as it is, whatever the settings files say; upstream's `process.env`.
    pub fn shell(&self, name: &str) -> Option<&str> {
        self.shell.get(name).map(String::as_str)
    }

    pub fn source_of(&self, name: &str) -> Option<String> {
        self.value(name)?;
        self.sources.get(name).cloned()
    }

    /// Every value in effect: what a helper process (the assistant) is run with.
    pub fn environment(&self) -> Vec<(String, String)> {
        self.values.iter().map(|(k, v)| (k.clone(), v.clone())).collect()
    }

    /// A setting a command needs; a `config` error when it is not set.
    pub fn need(&self, name: &str, what: &str) -> Result<String> {
        self.value(name)
            .ok_or_else(|| Error::config(format!("{name} is not set ({what}). Set it with: {} config set {name} <value>", brand::EXECUTABLE)))
    }

    fn required(&self, name: &str) -> Result<String> {
        self.value(name).ok_or_else(|| {
            Error::config(format!("{name} is not set. Set it in the shell, in {}, in ./.env, or with {}.", join(&self.tool_dir, ".env"), flag_of(name)))
        })
    }

    fn required_dir(&self, name: &str) -> Result<String> {
        let value = self.required(name)?;
        if !std::path::Path::new(&value).is_absolute() {
            return Err(Error::config(format!("{name} must be an absolute path, got \"{value}\".")));
        }
        Ok(value)
    }

    /// The folder that holds the tree.
    pub fn root(&self) -> Result<String> {
        self.required_dir(&brand::env("ROOT"))
    }

    /// The folder where untype saves its meeting folders.
    pub fn meetings_dir(&self) -> Result<String> {
        let name = brand::env("MEETINGS_DIR");
        let dir = self.required_dir(&name)?;
        if !exists(&dir) {
            return Err(Error::config(format!("{name} does not exist: {dir}")));
        }
        Ok(dir)
    }

    /// The mail command (m365mail, or a program that answers the same way).
    pub fn mail_command(&self) -> Result<String> {
        self.required(&brand::env("MAIL_COMMAND"))
    }
}

/// The tool's folder, readable by the user only.
fn make_private_dir(dir: &str) -> Result<()> {
    if exists(dir) {
        return Ok(());
    }
    let mut builder = std::fs::DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        builder.mode(0o700);
    }
    builder.create(dir)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn env_file_lines() {
        let got = parse_env_file("# note\nexport A = 1\nB=\"two words\"\n=x\nC='q'\r\nA=3\n");
        assert_eq!(got, vec![("A".to_string(), "3".to_string()), ("B".to_string(), "two words".to_string()), ("C".to_string(), "q".to_string())]);
    }

    #[test]
    fn a_missing_setting_is_an_error_that_names_it() {
        let home = std::env::temp_dir().join(format!("worktrail-config-{}", std::process::id()));
        let config = Config::new(ConfigInputs { home_dir: home.to_string_lossy().into_owned(), cwd: home.to_string_lossy().into_owned(), ..Default::default() }).unwrap();
        let error = config.root().unwrap_err();
        assert_eq!(error.kind, "config");
        assert!(error.message.starts_with("WORKTRAIL_ROOT is not set."), "{}", error.message);
        assert!(error.message.ends_with("or with --root."));
        std::fs::remove_dir_all(home).unwrap();
    }

    #[test]
    fn a_flag_wins_over_the_shell() {
        let home = std::env::temp_dir().join(format!("worktrail-config-flag-{}", std::process::id()));
        let config = Config::new(ConfigInputs {
            env: vec![("WORKTRAIL_ROOT".into(), "/from/shell".into())],
            home_dir: home.to_string_lossy().into_owned(),
            cwd: home.to_string_lossy().into_owned(),
            flags: Flags { root: Some("/from/flag".into()), ..Default::default() },
        })
        .unwrap();
        assert_eq!(config.root().unwrap(), "/from/flag");
        assert_eq!(config.source_of("WORKTRAIL_ROOT").as_deref(), Some("flag"));
        std::fs::remove_dir_all(home).unwrap();
    }
}
