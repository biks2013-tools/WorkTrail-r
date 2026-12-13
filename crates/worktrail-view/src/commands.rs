//! The door to the tree: one command of the tool, by its words, answered as JSON. In place of upstream's
//! app/Sources/WorktreeKit/WorktreeCLI.swift, which started the program for every call; here the application gives
//! an object that runs the command in process (`worktrail::Engine`), and a test gives the same or a stand-in.
//! This crate never names the command line's crate: it would bring the platform under the view logic.

use serde::de::DeserializeOwned;
use serde_json::Value;
use std::sync::Arc;
pub use worktrail_core::Error;

/// A step forward of a long command (`--progress`), as upstream's `CLIProgress`.
#[derive(Debug, Clone, PartialEq)]
pub struct Step {
    pub step: String,
    pub done: usize,
    pub total: usize,
}

/// What hears the steps of one call.
pub type Told = Arc<dyn Fn(Step) + Send + Sync>;

/// One call: the command's words and arguments, what it reads where it is given "-", and who hears its steps.
#[derive(Clone, Default)]
pub struct Call {
    pub arguments: Vec<String>,
    pub input: Option<String>,
    pub told: Option<Told>,
}

impl Call {
    pub fn new<S: AsRef<str>>(arguments: impl IntoIterator<Item = S>) -> Call {
        Call { arguments: arguments.into_iter().map(|one| one.as_ref().to_string()).collect(), input: None, told: None }
    }

    pub fn input(mut self, text: impl Into<String>) -> Call {
        self.input = Some(text.into());
        self
    }

    pub fn told(mut self, told: Told) -> Call {
        self.told = Some(told);
        self
    }
}

/// What runs the tool's commands. A call blocks until the command answered; an error keeps its kind and message.
pub trait Commands: Send + Sync {
    fn run(&self, call: &Call) -> Result<Value, Error>;
}

/// The answer of a command as the type that reads it. An answer the type cannot read is an error of kind `answer`
/// that says which command it was: the two sides are out of step, which a test must catch.
pub fn read<T: DeserializeOwned>(commands: &dyn Commands, call: &Call) -> Result<T, Error> {
    let value = commands.run(call)?;
    serde_json::from_value(value).map_err(|error| Error::new("answer", format!("The answer of \"{}\" could not be read: {error}", call.arguments.iter().take(3).cloned().collect::<Vec<_>>().join(" "))))
}

/// Arguments from pieces: `words!["node", "show", node]` with anything that is text.
#[macro_export]
macro_rules! words {
    ($($one:expr),* $(,)?) => { vec![$(::std::string::ToString::to_string(&$one)),*] };
}
