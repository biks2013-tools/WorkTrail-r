//! Port of src/settings.ts: `config show / set / unset / check`, the assistant's commands (which run the
//! assistant's own program) and `node claude`.
//!
//! Upstream starts the assistant's program with the Node that runs upstream itself (`process.execPath`). This
//! program is not run by Node, so which Node to use is a setting, `WORKTRAIL_APP_NODE`: asked for where the
//! assistant's program is started, an error naming it when it is not set.

use crate::brand;
use crate::config::{Config, read_env_file};
use crate::errors::{Error, Result};
use crate::paths::{dirname, exists, is_absolute, join};
use crate::ports::{Programs, Ran, Run, iso_of};
use crate::store::MARKER;
use crate::text::{is_js_space, js_re, js_trim, utf16_len, utf16_slice};
use serde_json::{Value, json};
use worktrail_contract::Object;

fn env(name: &str) -> String {
    brand::env(name)
}

/// The settings of the tool itself; a provider's own variables are listed by `assistant providers`.
pub fn known() -> Vec<(String, String)> {
    let exe = brand::EXECUTABLE;
    [
        ("ROOT", "the folder that holds the tree".to_string()),
        ("MEETINGS_DIR", "where untype saves meeting folders".to_string()),
        ("MAIL_COMMAND", "the m365mail executable".to_string()),
        ("STUDIO_COMMAND", "the untype-studio executable (meeting open)".to_string()),
        ("SOFFICE_COMMAND", "LibreOffice's soffice (file render: Office documents shown page by page)".to_string()),
        ("CMUX_COMMAND", "the cmux command (node claude), e.g. /Applications/cmux.app/Contents/Resources/bin/cmux".to_string()),
        ("CLAUDE_TERMINAL", "where Claude Code opens (node claude): cmux, ghostty or herdr".to_string()),
        ("GHOSTTY_APP", "the Ghostty app, e.g. /Applications/Ghostty.app (when the terminal is ghostty)".to_string()),
        ("HERDR_COMMAND", "the herdr command, e.g. ~/.local/bin/herdr (when the terminal is herdr)".to_string()),
        ("CLAUDE_COMMAND", "what starts Claude Code in the terminal (node claude), e.g. claude-max or claude".to_string()),
        ("CLAUDE_MODEL", "the model Claude Code starts with (node claude), e.g. claude-opus-5-5; not set: Claude Code's own choice".to_string()),
        ("APP_NODE", "the Node.js that runs the assistant's program and the scripts of decks".to_string()),
        ("APP_CLI", format!("the {exe} program the app runs")),
        ("APP_AGENT", "the built assistant (agent/dist/src/main.js)".to_string()),
        ("AGENT_LLM_PROVIDER", "the assistant's model provider".to_string()),
        ("AGENT_LLM_MODEL", "the assistant's model".to_string()),
        ("", "the key of the Tavily search service (web search; the assistant's web_search), from tavily.com".to_string()),
        ("AGENT_TOOLS_OFF", "the assistant's tools that are switched off, with commas between (assistant enable / disable); not set: none is off".to_string()),
    ]
    .into_iter()
    .map(|(name, what)| (if name.is_empty() { "TAVILY_API_KEY".to_string() } else { env(name) }, what))
    .collect()
}

/// Values that are never printed: keys, tokens, passwords.
pub fn is_secret(key: &str) -> bool {
    ["KEY", "TOKEN", "SECRET", "PASSWORD", "CREDENTIAL"].iter().any(|word| key.contains(word))
}

fn row(config: &Config, key: &str, what: Option<&str>) -> Value {
    let value = config.value(key);
    let secret = is_secret(key);
    let mut out = Object::new();
    out.insert("key".into(), json!(key));
    if let Some(what) = what {
        out.insert("what".into(), json!(what));
    }
    out.insert("set".into(), json!(value.is_some()));
    out.insert("secret".into(), json!(secret));
    out.insert("value".into(), if secret { Value::Null } else { json!(value) });
    out.insert("source".into(), json!(config.source_of(key)));
    Value::Object(out)
}

/// The tool's settings and everything else its two files hold, with where each value comes from. Secrets: only
/// whether they are set.
pub fn show_config(config: &Config) -> Value {
    let known = known();
    let mut others: Vec<String> = Vec::new();
    for (key, _) in read_env_file(&config.tool_file).into_iter().chain(read_env_file(&config.local_file)) {
        if !others.contains(&key) && !known.iter().any(|(k, _)| *k == key) {
            others.push(key);
        }
    }
    crate::text::js_sort(&mut others);
    json!({
        "file": config.tool_file,
        "localFile": if exists(&config.local_file) { json!(config.local_file) } else { Value::Null },
        "settings": known.iter().map(|(key, what)| row(config, key, Some(what))).collect::<Vec<_>>(),
        "others": others.iter().map(|key| row(config, key, None)).collect::<Vec<_>>(),
    })
}

fn check_key(key: &str) -> Result<()> {
    if !js_re!(r"^[A-Z][A-Z0-9_]*$").is_match(key) {
        return Err(Error::usage(format!("\"{key}\" is not a setting's name: capital letters, digits and \"_\".")));
    }
    Ok(())
}

/// Replaces or adds lines of the tool's file (none takes a line away); the other lines stay as they are. The
/// file is the user's only (0600).
pub fn write_settings(config: &Config, changes: &[(&str, Option<&str>)]) -> Result<()> {
    for (key, value) in changes {
        check_key(key)?;
        if let Some(value) = value {
            if value.contains(['\r', '\n']) {
                return Err(Error::usage(format!("The value of {key} must be one line.")));
            }
            if js_trim(value).is_empty() {
                return Err(Error::usage(format!("The value of {key} is empty. To take the setting away: {} config unset {key}", brand::EXECUTABLE)));
            }
        }
    }
    let file = &config.tool_file;
    let mut lines: Vec<String> = if exists(file) {
        let text = String::from_utf8_lossy(&std::fs::read(file)?).into_owned();
        text.split('\n').map(|line| line.strip_suffix('\r').unwrap_or(line).to_string()).collect()
    } else {
        Vec::new()
    };
    while lines.last().is_some_and(String::is_empty) {
        lines.pop();
    }
    for (key, value) in changes {
        // The key holds only capital letters, digits and "_": nothing of it means anything in a pattern.
        let pattern = regex::Regex::new(&format!(r"^{S}*(export{S}+)?{key}{S}*=", S = crate::text::JS_S)).map_err(|e| Error::internal(e.to_string()))?;
        // A value with spaces or "#" is quoted so that every reader of the file takes it whole.
        let text = value.map(|value| {
            let quoted = value.chars().any(|c| is_js_space(c) || matches!(c, '#' | '"' | '\''));
            format!("{key}={}", if quoted { serde_json::to_string(value).unwrap_or_default() } else { value.to_string() })
        });
        let at = lines.iter().position(|line| pattern.is_match(line));
        // The first line of the setting keeps its place; a second line of the same setting goes.
        let mut next = Vec::with_capacity(lines.len() + 1);
        for (index, line) in lines.into_iter().enumerate() {
            if !pattern.is_match(&line) {
                next.push(line);
            } else if Some(index) == at
                && let Some(text) = &text {
                    next.push(text.clone());
                }
        }
        lines = next;
        if at.is_none()
            && let Some(text) = text {
                lines.push(text);
            }
    }
    private_dir(&dirname(file))?;
    let draft = format!("{file}.new");
    private_file(&draft, format!("{}\n", lines.join("\n")).as_bytes())?;
    std::fs::rename(&draft, file)?;
    Ok(())
}

/// Makes a folder (and those above it) for the user only; one that is there is left as it is.
pub fn private_dir(dir: &str) -> Result<()> {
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

/// Writes a file for the user only (0600), also when it was there with other rights.
pub fn private_file(path: &str, bytes: &[u8]) -> Result<()> {
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    use std::io::Write;
    options.open(path)?.write_all(bytes)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600))?;
    }
    Ok(())
}

pub fn set_config(config: &Config, key: &str, value: &str) -> Result<Value> {
    let value = js_trim(value);
    write_settings(config, &[(key, Some(value))])?;
    Ok(json!({ "key": key, "set": true, "secret": is_secret(key), "value": if is_secret(key) { Value::Null } else { json!(value) }, "file": config.tool_file }))
}

pub fn unset_config(config: &Config, key: &str) -> Result<Value> {
    check_key(key)?;
    let was = read_env_file(&config.tool_file).iter().any(|(k, _)| k == key);
    if was {
        write_settings(config, &[(key, None)])?;
    }
    Ok(json!({ "key": key, "removed": was, "file": config.tool_file }))
}

pub const TERMINALS: [&str; 3] = ["cmux", "ghostty", "herdr"];

/// What a program said when it was asked something short: its error text, else its answer, else why it did not
/// run.
fn said_of(ran: &Ran, program: &str) -> String {
    
    if !ran.stderr.is_empty() {
        ran.stderr.clone()
    } else if !ran.stdout.is_empty() {
        ran.stdout.clone()
    } else {
        ran.error.as_ref().map(|code| format!("spawnSync {program} {code}")).unwrap_or_default()
    }
}

/// Whether what the settings name is there and usable. Reads only; the mailbox is asked who is signed in.
pub fn check_config(config: &Config, programs: &dyn Programs) -> Value {
    let exe = brand::EXECUTABLE;
    let mut findings: Vec<Value> = Vec::new();
    let mut add = |key: &str, ok: bool, message: String| findings.push(json!({ "key": key, "ok": ok, "message": message }));
    let unset = |key: &str| format!("Not set. Set it with: {exe} config set {key} <value>");

    let root_key = env("ROOT");
    match config.value(&root_key) {
        None => add(&root_key, false, unset(&root_key)),
        Some(root) if !is_absolute(&root) => add(&root_key, false, format!("Must be an absolute path, got \"{root}\".")),
        Some(root) if !exists(&root) => add(&root_key, false, format!("{root} does not exist. Create it with: {exe} init")),
        Some(root) if !exists(&join(&root, MARKER)) => add(&root_key, false, format!("{root} is not set up as a tree yet. Run: {exe} init (or adopt folders that exist).")),
        Some(root) => add(&root_key, true, root),
    }
    let meetings_key = env("MEETINGS_DIR");
    match config.value(&meetings_key) {
        None => add(&meetings_key, false, unset(&meetings_key)),
        Some(dir) if !is_absolute(&dir) => add(&meetings_key, false, format!("Must be an absolute path, got \"{dir}\".")),
        Some(dir) if !exists(&dir) => add(&meetings_key, false, format!("{dir} does not exist.")),
        Some(dir) => add(&meetings_key, true, dir),
    }
    let mail_key = env("MAIL_COMMAND");
    match config.value(&mail_key) {
        None => add(&mail_key, false, unset(&mail_key)),
        Some(command) if !programs.executable(&command) => add(&mail_key, false, format!("{command} is not a program that can be run.")),
        Some(command) => {
            let args = ["auth".to_string(), "status".to_string()];
            let done = programs.run(&Run { timeout_ms: Some(30_000), ..Run::new(&command, &args) });
            let who = serde_json::from_str::<Value>(&done.stdout).ok().and_then(|answer| {
                let named = match answer.get("mail") {
                    None | Some(Value::Null) => answer.get("displayName"),
                    mail => mail,
                };
                named.and_then(Value::as_str).map(str::to_string)
            });
            match who {
                Some(who) if done.code == Some(0) => add(&mail_key, true, format!("Signed in as {who}.")),
                _ => {
                    let said = if done.stderr.is_empty() { done.stdout.as_str() } else { done.stderr.as_str() };
                    let message = format!("Not signed in to the mailbox. Run: {command} auth login. {}", utf16_slice(js_trim(said), 0, 200));
                    add(&mail_key, false, js_trim(&message).to_string());
                }
            }
        }
    }
    // Optional: only `meeting open` needs it, so not being set is not a failure.
    for name in ["STUDIO_COMMAND", "SOFFICE_COMMAND", "CMUX_COMMAND", "HERDR_COMMAND"] {
        let key = env(name);
        if let Some(path) = config.value(&key) {
            let ok = programs.executable(&path);
            add(&key, ok, if ok { path } else { format!("{path} is not a program that can be run.") });
        }
    }
    let ghostty_key = env("GHOSTTY_APP");
    if let Some(app) = config.value(&ghostty_key) {
        let ok = exists(&app);
        add(&ghostty_key, ok, if ok { app } else { format!("{app} is not there.") });
    }
    let terminal_key = env("CLAUDE_TERMINAL");
    if let Some(terminal) = config.value(&terminal_key) {
        let known = TERMINALS.contains(&terminal.as_str());
        let needs = env(match terminal.as_str() {
            "cmux" => "CMUX_COMMAND",
            "ghostty" => "GHOSTTY_APP",
            _ => "HERDR_COMMAND",
        });
        let has = config.value(&needs).is_some();
        let message = if !known {
            format!("\"{terminal}\" is not one of {}.", TERMINALS.join(", "))
        } else if !has {
            format!("{terminal}, but {needs} is not set.")
        } else {
            terminal.clone()
        };
        add(&terminal_key, known && has, message);
    }
    let agent_key = env("APP_AGENT");
    match config.value(&agent_key) {
        None => add(&agent_key, false, unset(&agent_key)),
        Some(agent) if !exists(&agent) => add(&agent_key, false, format!("{agent} does not exist. Build the assistant: cd agent && npm install && npm run build.")),
        Some(agent) => add(&agent_key, true, agent),
    }
    let provider_key = env("AGENT_LLM_PROVIDER");
    match (config.value(&provider_key), config.value(&env("AGENT_LLM_MODEL"))) {
        (Some(provider), Some(model)) => add(&provider_key, true, format!("{provider} / {model} (try it with: {exe} assistant test)")),
        _ => add(&provider_key, false, format!("The assistant has no model. Choose one with: {exe} assistant use <provider> <model>")),
    }
    let ok = findings.iter().all(|f| f["ok"] == true);
    json!({ "ok": ok, "findings": findings })
}

// The assistant's models: asked of the assistant's own program, which knows the providers.

/// What an operation that runs the assistant's program needs.
pub struct Agent<'a> {
    pub config: &'a Config,
    pub programs: &'a dyn Programs,
    /// This program, for the assistant to run in its turn.
    pub cli: Option<&'a str>,
}

/// JavaScript's `String(value)` for what a JSON answer can hold.
pub(crate) fn js_string(value: Option<&Value>) -> String {
    match value {
        None => "undefined".to_string(),
        Some(Value::String(text)) => text.clone(),
        Some(Value::Number(n)) => n.as_f64().map(worktrail_office::js::number).unwrap_or_else(|| n.to_string()),
        Some(Value::Object(_)) => "[object Object]".to_string(),
        Some(Value::Array(items)) => items.iter().map(|item| if item.is_null() { String::new() } else { js_string(Some(item)) }).collect::<Vec<_>>().join(","),
        Some(other) => other.to_string(),
    }
}

impl Agent<'_> {
    /// What the assistant's program needs besides the settings: where it keeps the conversations, and this
    /// program with the settings in effect.
    #[allow(clippy::type_complexity)]
    fn own_tools(&self) -> Result<(Vec<(String, String)>, Vec<String>)> {
        let mut flags = Vec::new();
        for (name, flag) in [("ROOT", "--root"), ("MEETINGS_DIR", "--meetings-dir"), ("MAIL_COMMAND", "--mail-command")] {
            if let Some(value) = self.config.value(&env(name)) {
                flags.push(flag.to_string());
                flags.push(value);
            }
        }
        let cli = self.cli.ok_or_else(|| Error::internal("this program was started without its own path, which the assistant needs to run it"))?;
        Ok((vec![(env("AGENT_HOME"), join(&self.config.tool_dir, "agent")), (env("AGENT_CLI"), cli.to_string())], flags))
    }

    fn run(&self, args: &[String], input: Option<&str>, more: &[(String, String)]) -> Result<Value> {
        let key = env("APP_AGENT");
        let agent = self.config.need(&key, "the built assistant, agent/dist/src/main.js")?;
        if !exists(&agent) {
            return Err(Error::config(format!("{key} points to {agent}, which does not exist. Build the assistant: cd agent && npm install && npm run build.")));
        }
        let node = self.config.need(&env("APP_NODE"), "the Node.js that runs the assistant's program, e.g. /opt/homebrew/bin/node")?;
        let mut all = vec![agent];
        all.extend(args.iter().cloned());
        let environment = self.config.environment();
        let done = self.programs.run(&Run { input: Some(input.unwrap_or("")), env: Some(&environment), more, ..Run::new(&node, &all) });
        if let Some(code) = &done.error {
            return Err(Error::new("assistant", format!("The assistant could not be run: spawn {node} {code}")));
        }
        let last = js_trim(&done.stdout).split('\n').next_back().unwrap_or("");
        let Ok(answer) = serde_json::from_str::<Value>(last) else {
            let said = js_trim(&done.stderr);
            let tail = utf16_slice(said, utf16_len(said).saturating_sub(300), usize::MAX);
            return Err(Error::new("assistant", js_trim(&format!("The assistant gave no answer. {tail}")).to_string()));
        };
        if answer.get("type").and_then(Value::as_str) == Some("fatal") {
            return Err(Error::new("assistant", js_string(answer.get("message"))));
        }
        Ok(answer)
    }

    fn providers(&self) -> Result<Vec<Value>> {
        Ok(self.run(&["catalog".to_string()], None, &[])?.get("providers").and_then(Value::as_array).cloned().unwrap_or_default())
    }

    fn tools(&self) -> Result<Vec<Value>> {
        Ok(self.run(&["tools".to_string()], None, &[])?.get("tools").and_then(Value::as_array).cloned().unwrap_or_default())
    }
}

fn chosen(config: &Config) -> Option<(String, String)> {
    Some((config.value(&env("AGENT_LLM_PROVIDER"))?, config.value(&env("AGENT_LLM_MODEL"))?))
}

fn id_of(value: &Value) -> &str {
    value.get("id").and_then(Value::as_str).unwrap_or("")
}

fn name_of(value: &Value) -> &str {
    value.get("name").and_then(Value::as_str).unwrap_or("")
}

fn ids(all: &[Value]) -> String {
    all.iter().map(id_of).collect::<Vec<_>>().join(", ")
}

/// The providers with what each needs and whether it is set up. A provider's models are listed when it is named.
pub fn assistant_providers(agent: &Agent, only: Option<&str>, configured: bool) -> Result<Value> {
    let all = agent.providers()?;
    if let Some(only) = only {
        return all.iter().find(|p| id_of(p) == only).cloned().ok_or_else(|| Error::not_found(format!("No provider \"{only}\". The providers: {}", ids(&all))));
    }
    let listed: Vec<Value> = all
        .iter()
        .filter(|p| !configured || p.get("configured").is_some_and(truthy))
        .map(|p| {
            let mut rest = p.as_object().cloned().unwrap_or_default();
            let models = rest.shift_remove("models").and_then(|m| m.as_array().map(Vec::len)).unwrap_or(0);
            rest.insert("models".into(), json!(models));
            Value::Object(rest)
        })
        .collect();
    Ok(json!({ "chosen": chosen(agent.config).map(|(provider, model)| json!({ "provider": provider, "model": model })), "providers": listed }))
}

/// JavaScript's idea of a value that counts as true.
pub(crate) fn truthy(value: &Value) -> bool {
    match value {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64().is_some_and(|n| n != 0.0 && !n.is_nan()),
        Value::String(s) => !s.is_empty(),
        _ => true,
    }
}

fn pair(config: &Config, provider: Option<&str>, model: Option<&str>) -> Result<(String, String)> {
    if let (Some(provider), Some(model)) = (provider, model) {
        return Ok((provider.to_string(), model.to_string()));
    }
    chosen(config).ok_or_else(|| Error::config(format!("The assistant has no model. Choose one with: {} assistant use <provider> <model>", brand::EXECUTABLE)))
}

/// Asks the model for one word: {ok, message, ms}.
pub fn assistant_test(agent: &Agent, provider: Option<&str>, model: Option<&str>) -> Result<Value> {
    let (provider, model) = pair(agent.config, provider, model)?;
    let answer = agent.run(&["test".to_string(), provider.clone(), model.clone()], None, &[])?;
    let mut out = Object::new();
    out.insert("provider".into(), json!(provider));
    out.insert("model".into(), json!(model));
    for (key, value) in answer.as_object().cloned().unwrap_or_default() {
        out.insert(key, value);
    }
    Ok(Value::Object(out))
}

/// Makes a model the assistant's. It must be a model of a provider that is set up.
pub fn assistant_use(agent: &Agent, provider: &str, model: &str) -> Result<Value> {
    let exe = brand::EXECUTABLE;
    let all = agent.providers()?;
    let found = all.iter().find(|p| id_of(p) == provider).ok_or_else(|| Error::not_found(format!("No provider \"{provider}\". The providers: {}", ids(&all))))?;
    if !found.get("configured").is_some_and(truthy) {
        return Err(Error::config(format!("The provider \"{provider}\" is not set up. What it needs: {exe} assistant providers {provider}")));
    }
    if !found.get("models").and_then(Value::as_array).is_some_and(|models| models.iter().any(|m| id_of(m) == model)) {
        return Err(Error::not_found(format!("\"{model}\" is not a model of {provider}. Its models: {exe} assistant providers {provider}")));
    }
    write_settings(agent.config, &[(&env("AGENT_LLM_PROVIDER"), Some(provider)), (&env("AGENT_LLM_MODEL"), Some(model))])?;
    Ok(json!({ "provider": provider, "model": model, "file": agent.config.tool_file }))
}

/// The names in the list of tools that are switched off. The list names exceptions, so a setting that is not
/// there means that no tool is off (upstream's design choice of 2026-12-09, P-213, put to the user); it is not a
/// value replaced by a default.
fn named_off(config: &Config) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    if let Some(value) = config.value(&env("AGENT_TOOLS_OFF")) {
        for name in value.split(',').map(js_trim).filter(|name| !name.is_empty()) {
            if !out.iter().any(|n| n == name) {
                out.push(name.to_string());
            }
        }
    }
    out
}

fn listed(config: &Config, all: &[Value], named: &[String]) -> Value {
    let is_off = |tool: &Value| named.iter().any(|n| n == name_of(tool));
    json!({
        "tools": all.iter().map(|tool| {
            let mut row = tool.as_object().cloned().unwrap_or_default();
            row.insert("off".into(), json!(is_off(tool)));
            Value::Object(row)
        }).collect::<Vec<_>>(),
        "off": all.iter().filter(|tool| is_off(tool)).map(name_of).collect::<Vec<_>>(),
        // Names in the list that are no tool of this assistant (of another version): they switch nothing off.
        "unknown": named.iter().filter(|name| !all.iter().any(|tool| name_of(tool) == *name)).collect::<Vec<_>>(),
        "file": config.tool_file,
    })
}

/// Every tool of the assistant, from its own program, with whether the user switched it off. None is ever left out.
pub fn assistant_tools(agent: &Agent) -> Result<Value> {
    let all = agent.tools()?;
    Ok(listed(agent.config, &all, &named_off(agent.config)))
}

/// Switches tools of the assistant on or off, by name. A running assistant has the change when it is started again.
pub fn assistant_switch(agent: &Agent, names: &[String], on: bool) -> Result<Value> {
    let all = agent.tools()?;
    for name in names {
        if !all.iter().any(|tool| name_of(tool) == name) {
            return Err(Error::not_found(format!("No tool \"{name}\" of the assistant. Its tools: {} assistant tools", brand::EXECUTABLE)));
        }
    }
    // Names that are no tool any more are dropped from the list as it is written.
    let before: Vec<String> = named_off(agent.config).into_iter().filter(|name| all.iter().any(|tool| name_of(tool) == name)).collect();
    let after: Vec<String> = all
        .iter()
        .map(|tool| name_of(tool).to_string())
        .filter(|name| if on { before.contains(name) && !names.contains(name) } else { before.contains(name) || names.contains(name) })
        .collect();
    let key = env("AGENT_TOOLS_OFF");
    if !after.is_empty() {
        write_settings(agent.config, &[(&key, Some(&after.join(",")))])?;
    } else if read_env_file(&agent.config.tool_file).iter().any(|(k, _)| *k == key) {
        write_settings(agent.config, &[(&key, None)])?;
    }
    Ok(listed(agent.config, &all, &after))
}

/// The node a question is about: its id and its path.
#[derive(Debug, Clone)]
pub struct Focus {
    pub id: String,
    pub path: String,
}

fn focus_json(focus: Option<&Focus>) -> Value {
    focus.map(|f| json!({ "id": f.id, "path": f.path })).unwrap_or(Value::Null)
}

fn path_json(focus: Option<&Focus>) -> Value {
    focus.map(|f| json!(f.path)).unwrap_or(Value::Null)
}

/// An answer that starts with the keys given and goes on with those of the assistant's own (one of the same
/// name takes the place of the first, where it stood).
fn with_answer(first: Vec<(&str, Value)>, answer: &Value) -> Value {
    let mut out = Object::new();
    for (key, value) in first {
        out.insert(key.to_string(), value);
    }
    for (key, value) in answer.as_object().cloned().unwrap_or_default() {
        out.insert(key, value);
    }
    Value::Object(out)
}

/// One question to the assistant, about a node or (no focus) the whole tree; it goes on from the conversation
/// kept for that node, or starts a new one. Nobody is there to say yes, so changes that need it are refused and
/// listed.
pub fn assistant_ask(agent: &Agent, focus: Option<&Focus>, text: &str, fresh: bool) -> Result<Value> {
    if js_trim(text).is_empty() {
        return Err(Error::usage("The question is empty."));
    }
    pair(agent.config, None, None)?;
    let (more, flags) = agent.own_tools()?;
    let mut args = vec!["ask".to_string()];
    args.extend(flags);
    let input = json!({ "focus": focus_json(focus), "text": text, "fresh": fresh }).to_string();
    let answer = agent.run(&args, Some(&input), &more)?;
    Ok(with_answer(vec![("node", path_json(focus)), ("question", json!(js_trim(text)))], &answer))
}

/// The keys of the conversations that are kept: "tree" and "node:<id>".
pub fn assistant_conversations(agent: &Agent) -> Result<Vec<String>> {
    pair(agent.config, None, None)?;
    let (more, _) = agent.own_tools()?;
    let answer = agent.run(&["conversations".to_string()], Some(""), &more)?;
    Ok(answer.get("keys").and_then(Value::as_array).map(|keys| keys.iter().map(|k| js_string(Some(k))).collect()).unwrap_or_default())
}

pub fn assistant_history(agent: &Agent, focus: Option<&Focus>, id: Option<u64>) -> Result<Value> {
    pair(agent.config, None, None)?;
    let (more, flags) = agent.own_tools()?;
    let mut args = vec!["history".to_string()];
    args.extend(flags);
    let mut input = Object::new();
    input.insert("focus".into(), focus_json(focus));
    let mut out = Object::new();
    out.insert("node".into(), path_json(focus));
    if let Some(id) = id {
        input.insert("id".into(), json!(id));
        out.insert("id".into(), json!(id));
    }
    let answer = agent.run(&args, Some(&Value::Object(input).to_string()), &more)?;
    out.insert("history".into(), answer.get("history").cloned().unwrap_or(Value::Null));
    Ok(Value::Object(out))
}

/// The earlier conversations of a node, newest first, kept until the user deletes them.
pub fn assistant_past(agent: &Agent, focus: Option<&Focus>) -> Result<Value> {
    pair(agent.config, None, None)?;
    let (more, _) = agent.own_tools()?;
    let answer = agent.run(&["past".to_string()], Some(&json!({ "focus": focus_json(focus) }).to_string()), &more)?;
    Ok(json!({ "node": path_json(focus), "past": answer.get("past").cloned().unwrap_or(Value::Null) }))
}

pub fn assistant_move(agent: &Agent, from: Option<&Focus>, to: Option<&Focus>) -> Result<Value> {
    pair(agent.config, None, None)?;
    let (more, _) = agent.own_tools()?;
    agent.run(&["transfer".to_string()], Some(&json!({ "from": focus_json(from), "to": focus_json(to) }).to_string()), &more)?;
    Ok(json!({ "from": path_json(from), "to": path_json(to), "moved": true }))
}

pub fn assistant_forget(agent: &Agent, focus: Option<&Focus>, id: u64) -> Result<Value> {
    pair(agent.config, None, None)?;
    let (more, _) = agent.own_tools()?;
    agent.run(&["forget".to_string()], Some(&json!({ "focus": focus_json(focus), "id": id }).to_string()), &more)?;
    Ok(json!({ "node": path_json(focus), "forgotten": id }))
}

/// The newest Claude Code session of a folder, or none when there was none: its file and when it last changed.
/// Claude Code keeps a folder's sessions in `<its home>/projects/<the path with every character that is not a
/// letter or digit as "-">/`, one `.jsonl` file each; its home is `CLAUDE_CONFIG_DIR` when that is set, else
/// `~/.claude`. A session started by hand in that folder is found the same way.
pub fn claude_session(dir: &str, config: &Config) -> Result<Option<(String, String)>> {
    let named = config.environment().into_iter().find(|(k, _)| k == "CLAUDE_CONFIG_DIR").map(|(_, v)| js_trim(&v).to_string()).filter(|v| !v.is_empty());
    // The user's home is where the tool's folder is: <home>/.tool-agents/<tool>.
    let home = named.unwrap_or_else(|| join(&dirname(&dirname(&config.tool_dir)), ".claude"));
    // Claude Code names a folder's sessions by its real path, also when it was reached through a link (upstream's
    // BUG-043). Every UTF-16 unit that is not a letter or digit of ASCII becomes a "-", as upstream's pattern does.
    let real = std::fs::canonicalize(dir)?.to_string_lossy().into_owned();
    let folder: String = real.encode_utf16().map(|unit| char::from_u32(u32::from(unit)).filter(char::is_ascii_alphanumeric).unwrap_or('-')).collect();
    let sessions = join(&join(&home, "projects"), &folder);
    if !exists(&sessions) {
        return Ok(None);
    }
    let mut newest: Option<(String, String)> = None;
    for entry in std::fs::read_dir(&sessions)? {
        let name = entry?.file_name().to_string_lossy().into_owned();
        if !name.ends_with(".jsonl") {
            continue;
        }
        let path = join(&sessions, &name);
        let meta = std::fs::metadata(&path)?;
        // An empty file is a session that never had a message: there is nothing to continue.
        if !meta.is_file() || meta.len() == 0 {
            continue;
        }
        let modified = iso_of(meta.modified()?);
        if newest.as_ref().is_none_or(|(_, at)| modified > *at) {
            newest = Some((path, modified));
        }
    }
    Ok(newest)
}

/// Opens Claude Code in a folder, in the terminal `WORKTRAIL_CLAUDE_TERMINAL` names:
///   cmux     a new workspace named after the node, shown in front (cmux must be running)
///   ghostty  a new Ghostty window in the folder; when Claude Code ends, the window stays as a shell
///   herdr    a new workspace of herdr named after the node (herdr must be running), the command typed in its pane
/// What is started is `WORKTRAIL_CLAUDE_COMMAND`, with `--model` when `WORKTRAIL_CLAUDE_MODEL` is set and
/// `--continue` when the folder has an earlier session. With `dry_run` nothing is opened: the answer says what
/// would run.
pub fn open_claude(config: &Config, programs: &dyn Programs, title: &str, dir: &str, dry_run: bool) -> Result<Value> {
    let terminal_key = env("CLAUDE_TERMINAL");
    let terminal = config.need(&terminal_key, &format!("where Claude Code opens: {}", TERMINALS.join(", ")))?;
    if !TERMINALS.contains(&terminal.as_str()) {
        return Err(Error::config(format!("{terminal_key} is \"{terminal}\"; it must be one of {}.", TERMINALS.join(", "))));
    }
    let claude = config.need(&env("CLAUDE_COMMAND"), "what starts Claude Code in the terminal, e.g. claude-max or claude")?;
    // Optional: without it no model is named and Claude Code uses its own.
    let model_key = env("CLAUDE_MODEL");
    let model = config.value(&model_key);
    if let Some(model) = &model
        && !js_re!(r"^[A-Za-z0-9._:\[\]-]+$").is_match(model) {
            return Err(Error::config(format!("{model_key} is \"{model}\", which is not a model's name (letters, digits, \".\", \"-\", \"_\", \":\", \"[\", \"]\").")));
        }
    let session = claude_session(dir, config)?;
    let command = format!("{claude}{}{}", model.as_ref().map(|m| format!(" --model {m}")).unwrap_or_default(), if session.is_some() { " --continue" } else { "" });
    let mut answer = Object::new();
    answer.insert("opened".into(), json!(title));
    answer.insert("folder".into(), json!(dir));
    answer.insert("terminal".into(), json!(terminal));
    answer.insert("command".into(), json!(command));
    answer.insert("model".into(), json!(model));
    answer.insert("continued".into(), json!(session.is_some()));
    answer.insert("lastSession".into(), json!(session.as_ref().map(|(_, modified)| modified)));
    let failed = |said: &str, hint: &str| Error::new("terminal", format!("{terminal} did not open \"{title}\": {said}. {hint}"));
    let quiet = [("CMUX_QUIET".to_string(), "1".to_string())];
    let ran = |program: &str, args: &[String]| {
        let done = programs.run(&Run { more: &quiet, timeout_ms: Some(30_000), ..Run::new(program, args) });
        let said = said_of(&done, program);
        let said = if said.is_empty() { "no answer".to_string() } else { said };
        (done.code == Some(0), done.stdout, utf16_slice(js_trim(&said), 0, 300))
    };
    let dry = |mut answer: Object, run: Value| {
        answer.insert("dryRun".into(), json!(true));
        answer.insert("run".into(), run);
        Value::Object(answer)
    };
    let strings = |all: &[&str]| all.iter().map(|s| s.to_string()).collect::<Vec<String>>();

    if terminal == "cmux" {
        let key = env("CMUX_COMMAND");
        let cmux = config.need(&key, "the cmux command, e.g. /Applications/cmux.app/Contents/Resources/bin/cmux")?;
        if !programs.executable(&cmux) {
            return Err(Error::config(format!("{key} points to {cmux}, which is not a program that can be run.")));
        }
        let run = strings(&[&cmux, "new-workspace", "--name", title, "--cwd", dir, "--command", &command, "--focus", "true"]);
        if dry_run {
            return Ok(dry(answer, json!([run])));
        }
        let (ok, out, said) = ran(&cmux, &run[1..]);
        // Upstream's /OK (\S+)/: the word after the first "OK " that has one.
        let workspace = out.match_indices("OK ").find_map(|(at, _)| {
            let rest = &out[at + 3..];
            let end = rest.find(is_js_space).unwrap_or(rest.len());
            (end > 0).then(|| rest[..end].to_string())
        });
        let Some(workspace) = workspace.filter(|_| ok) else {
            return Err(failed(&said, "Is cmux running?"));
        };
        answer.insert("workspace".into(), json!(workspace));
        answer.insert("with".into(), json!(cmux));
        return Ok(Value::Object(answer));
    }

    if terminal == "ghostty" {
        let key = env("GHOSTTY_APP");
        let app = config.need(&key, "the Ghostty app, e.g. /Applications/Ghostty.app")?;
        if !exists(&app) {
            return Err(Error::config(format!("{key} points to {app}, which is not there.")));
        }
        let Some(shell) = config.value("SHELL") else {
            return Err(Error::config("SHELL is not set: the shell Ghostty runs the command in (e.g. /bin/zsh)."));
        };
        // An interactive shell, so that a function or alias of the user (claude-max) is known; a shell is left
        // when Claude Code ends.
        let run = strings(&["/usr/bin/open", "-na", &app, "--args", &format!("--working-directory={dir}"), &format!("--title={title}"), "-e", &shell, "-ic", &format!("{command}; exec {shell} -il")]);
        if dry_run {
            return Ok(dry(answer, json!([run])));
        }
        let (ok, _, said) = ran(&run[0], &run[1..]);
        if !ok {
            return Err(failed(&said, "Is the path of Ghostty right?"));
        }
        answer.insert("with".into(), json!(app));
        return Ok(Value::Object(answer));
    }

    let key = env("HERDR_COMMAND");
    let herdr = config.need(&key, "the herdr command, e.g. ~/.local/bin/herdr")?;
    if !programs.executable(&herdr) {
        return Err(Error::config(format!("{key} points to {herdr}, which is not a program that can be run.")));
    }
    let create = strings(&[&herdr, "workspace", "create", "--cwd", dir, "--label", title, "--focus"]);
    if dry_run {
        return Ok(dry(answer, json!([create, [herdr, "pane", "run", "<the new workspace's pane>", command]])));
    }
    let (made_ok, made_out, made_said) = ran(&herdr, &create[1..]);
    let root_pane = serde_json::from_str::<Value>(&made_out).ok().and_then(|v| v.get("result")?.get("root_pane").cloned());
    let pane = root_pane.as_ref().and_then(|p| p.get("pane_id")).and_then(Value::as_str).map(str::to_string);
    let workspace = root_pane.as_ref().and_then(|p| p.get("workspace_id")).cloned().unwrap_or(Value::Null);
    let Some(pane) = pane.filter(|_| made_ok) else {
        return Err(failed(&made_said, "Is herdr running? Start it in a terminal: herdr"));
    };
    let (typed_ok, _, typed_said) = ran(&herdr, &strings(&["pane", "run", &pane, &command]));
    if !typed_ok {
        return Err(failed(&typed_said, "The workspace was made, but the command was not started in it."));
    }
    answer.insert("workspace".into(), workspace);
    answer.insert("pane".into(), json!(pane));
    answer.insert("with".into(), json!(herdr));
    Ok(Value::Object(answer))
}
