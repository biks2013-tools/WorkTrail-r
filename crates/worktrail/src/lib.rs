//! The command line of WorkTrail-r as a library: the frame of src/main.ts (the arguments read by the table of
//! commands, one operation of the core called, its answer given back), so that the program `worktrail`, a user
//! interface and a test all go through the same door, the table of commands, and get the same answers. What a
//! command does is in `worktrail_core::ops`.
//!
//! `Engine` is what a user interface holds: where the settings come from (environment, home, working folder) and
//! nothing else. Each call builds its own settings and context, so an engine can be shared between threads.

pub mod args;
mod commands;

use args::{ALWAYS, CommandTable, Values};
use unicode_normalization::UnicodeNormalization;
use worktrail_core::config::{Config, ConfigInputs, Flags};
use worktrail_core::{Error, brand};

/// What a command answers: JSON, or text as it is (`tree` without --json).
pub enum Reply {
    Json(serde_json::Value),
    Text(String),
    /// The help text, which ends with its own end of line.
    Help(&'static str),
}

/// Where a call gets what the program would get from its process: the settings' sources, the working folder,
/// the path of the program itself (what the assistant is told to run as the command line).
#[derive(Debug, Clone)]
pub struct Engine {
    pub env: Vec<(String, String)>,
    pub home_dir: String,
    pub cwd: String,
    pub program: Option<String>,
}

/// What hears how far a long command is: the step's name, how many are done, how many there are.
pub type Progress = std::sync::Arc<dyn Fn(&str, usize, usize) + Send + Sync>;

/// Where a command reads what it is given as "-".
#[derive(Default)]
pub enum Input<'a> {
    /// Nothing was given: a command that asks for "-" is refused. What a user interface gets unless it says more.
    #[default]
    Nothing,
    /// This text.
    Text(&'a str),
    /// The process's own standard input: only the program `worktrail` chooses it.
    Process,
}

/// What one call is given beside its arguments.
#[derive(Default)]
pub struct Given<'a> {
    pub input: Input<'a>,
    /// What hears the steps of `--progress`; without one they are told to nobody.
    pub progress: Option<Progress>,
}

impl Engine {
    /// The engine of this process: its environment, home and working folder.
    pub fn of_process() -> Result<Engine, Error> {
        Ok(Engine { env: std::env::vars().collect(), home_dir: home_dir()?, cwd: std::env::current_dir()?.to_string_lossy().into_owned(), program: std::env::current_exe().ok().map(|path| path.to_string_lossy().into_owned()) })
    }

    /// One command, as the program would run it: `argv` without the program's name, in one Unicode form.
    pub fn call(&self, argv: &[String], given: &Given) -> Result<Reply, Error> {
        let argv: Vec<String> = argv.iter().map(|arg| arg.nfc().collect()).collect();
        commands::with_io(self, given, || run(self, &argv))
    }

    /// The same, for a caller that wants the answer as JSON: text answers come as a JSON string.
    pub fn json(&self, argv: &[String], given: &Given) -> Result<serde_json::Value, Error> {
        Ok(match self.call(argv, given)? {
            Reply::Json(value) => value,
            Reply::Text(text) => serde_json::Value::String(text),
            Reply::Help(text) => serde_json::Value::String(text.to_string()),
        })
    }
}

pub fn pretty(value: &serde_json::Value) -> String {
    serde_json::to_string_pretty(value).expect("the answer is JSON")
}

fn run(engine: &Engine, argv: &[String]) -> Result<Reply, Error> {
    let table = CommandTable::load();
    let (values, positionals) = args::parse(&table, argv)?;
    if values.flag("version") {
        return Ok(Reply::Text(brand::VERSION.to_string()));
    }
    let first = positionals.first().map(String::as_str);
    let Some(first) = first.filter(|f| !values.flag("help") && *f != "help") else {
        return Ok(Reply::Help(include_str!("help.txt")));
    };
    // The longest name that is a command: "email folder add", "email add", "tree".
    let two = positionals.get(1).map(|second| format!("{first} {second}")).unwrap_or_default();
    let three = positionals.get(2).map(|third| format!("{two} {third}")).unwrap_or_default();
    let name = if table.command(&three).is_some() {
        three.as_str()
    } else if table.command(&two).is_some() {
        two.as_str()
    } else {
        first
    };
    let Some(command) = table.command(name) else {
        return Err(Error::usage(format!("Unknown command \"{}\". Run: {} help", if two.is_empty() { first } else { &two }, brand::EXECUTABLE)));
    };
    let rest = &positionals[name.split(' ').count()..];
    let stray: Vec<String> = values
        .0
        .iter()
        .map(|(given, _)| given)
        .filter(|given| !ALWAYS.iter().any(|(n, _, _)| n == given) && !command.options.iter().any(|o| o.name[2..] == **given))
        .map(|given| format!("--{given}"))
        .collect();
    if !stray.is_empty() {
        return Err(Error::usage(format!("\"{name}\" does not take {}.", stray.join(", "))));
    }
    let config = Config::new(ConfigInputs {
        env: engine.env.clone(),
        home_dir: engine.home_dir.clone(),
        cwd: engine.cwd.clone(),
        flags: Flags { root: owned(&values, "root"), meetings_dir: owned(&values, "meetings-dir"), mail_command: owned(&values, "mail-command") },
    })?;
    commands::run(name, rest, &values, &config)
}

fn owned(values: &Values, name: &str) -> Option<String> {
    values.text(name).map(str::to_string)
}

/// The user's home folder. There is no fallback: without one the tool's folder cannot be found.
fn home_dir() -> Result<String, Error> {
    let name = if cfg!(windows) { "USERPROFILE" } else { "HOME" };
    std::env::var(name).map_err(|_| Error::config(format!("{name} is not set: the folder that holds .tool-agents/{} cannot be found.", brand::CONFIG_FOLDER)))
}
