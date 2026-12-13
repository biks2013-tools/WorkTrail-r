//! Port of app/Sources/WorktreeKit/Assistant.swift: the pure parts of `AssistantProcess`, and the requests the
//! app sends to the agent (the dictionaries `AssistantModel.swift` gives `AssistantProcess.send`).
//!
//! The helper process itself (starting `node <agent> serve …`, its pipes, its end) is not here: the way to the
//! agent is a [`Transport`]. What is here: the command lines, how output is cut into lines, what is remembered
//! as the last error, how a line to the agent is framed, and how a one-off run's output is read.

use serde::de::DeserializeOwned;
use serde_json::{Value, json};

use super::events::{AssistantEvent, AssistantLine};
use super::extract::CliError;
use super::settings::AssistantSettings;
use crate::activity::Fresh;

/// The way to the assistant's program: lines out, and events in through `listen`.
pub trait Transport: Send + Sync {
    fn send(&self, line: &str) -> Result<(), String>;
    fn stop(&self);
}

/// The program and its arguments for the long-running agent: `node <agent> serve <cli flags…>`, run with
/// `settings.environment`.
pub fn serve_arguments(settings: &AssistantSettings, cli_arguments: &[String]) -> Vec<String> {
    let mut arguments = vec![settings.agent.clone(), "serve".to_string()];
    arguments.extend(cli_arguments.iter().cloned());
    arguments
}

/// Cuts what the agent prints into lines: bytes are kept until a line end (`\n`) comes; a line is read as
/// UTF-8, with what is not UTF-8 replaced.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LineBuffer {
    buffer: Vec<u8>,
}

impl LineBuffer {
    pub fn new() -> Self {
        Self::default()
    }

    /// The whole lines the new data completes.
    pub fn lines(&mut self, adding: &[u8]) -> Vec<String> {
        self.buffer.extend_from_slice(adding);
        let mut lines = Vec::new();
        while let Some(newline) = self.buffer.iter().position(|b| *b == 0x0A) {
            lines.push(String::from_utf8_lossy(&self.buffer[..newline]).into_owned());
            self.buffer.drain(..=newline);
        }
        lines
    }
}

/// What the app keeps as the agent's last error, to show when the process ends: the message of a `fatal` line,
/// or the last line the agent wrote to its error output.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LastError {
    last: String,
}

impl LastError {
    pub fn new() -> Self {
        Self::default()
    }

    /// A line of the agent's output: a `fatal` one is remembered.
    pub fn line(&mut self, line: &AssistantLine) {
        if let AssistantEvent::Fatal(message) = &line.event {
            self.last = message.clone();
        }
    }

    /// A piece of the agent's error output: its last line, when it has one, is remembered.
    pub fn error_output(&mut self, data: &[u8]) {
        let text = String::from_utf8_lossy(data);
        if let Some(last) = text.split(is_newline).rfind(|part| !part.is_empty()) {
            self.last = last.to_string();
        }
    }

    pub fn remembered(&self) -> &str {
        &self.last
    }
}

/// `Character.isNewline`
fn is_newline(c: char) -> bool {
    matches!(
        c,
        '\n' | '\r' | '\u{0B}' | '\u{0C}' | '\u{85}' | '\u{2028}' | '\u{2029}'
    )
}

/// Frames a request as the agent reads it: one JSON object on one line.
/// (The Swift writes `JSONSerialization`'s output, which also escapes `/` as `\/`; both are the same JSON.)
pub fn frame(request: &Value) -> String {
    let mut line = request.to_string();
    line.push('\n');
    line
}

/// Sends a request through the transport.
pub fn send(transport: &dyn Transport, request: &AssistantRequest) -> Result<(), String> {
    transport.send(&request.line())
}

/// The arguments for the agent's catalog of providers and models: `node <agent> catalog`.
pub fn catalog_arguments(settings: &AssistantSettings) -> Vec<String> {
    once_arguments(settings, &["catalog".to_string()])
}

/// What `catalog` says when its output is neither the catalog nor a `fatal` line.
pub const CATALOG_FAILURE: &str = "The assistant could not list its models.";

/// The arguments to ask a model for one word, with the settings as they are saved now: `node <agent> test p m`.
pub fn test_arguments(settings: &AssistantSettings, provider: &str, model: &str) -> Vec<String> {
    once_arguments(
        settings,
        &["test".to_string(), provider.to_string(), model.to_string()],
    )
}

/// What `test` says when its output is neither an answer nor a `fatal` line.
pub const TEST_FAILURE: &str = "The assistant could not try the model.";

/// The arguments of a one-off run: `node <agent> <arguments…>`, run with `settings.environment`, its error
/// output thrown away.
pub fn once_arguments(settings: &AssistantSettings, arguments: &[String]) -> Vec<String> {
    let mut all = vec![settings.agent.clone()];
    all.extend(arguments.iter().cloned());
    all
}

/// Reads the whole output of a one-off run: the answer, else the message of a failure printed as
/// `{"type":"fatal","message":…}` on the last line, else `failure`.
pub fn once_answer<T: DeserializeOwned>(output: &[u8], failure: &str) -> Result<T, CliError> {
    if let Ok(answer) = serde_json::from_slice::<T>(output) {
        return Ok(answer);
    }
    let text = String::from_utf8_lossy(output);
    if let Some(line) = text.split(is_newline).rfind(|part| !part.is_empty()) {
        let fresh = Fresh {
            id: 0,
            now: jiff::Timestamp::UNIX_EPOCH,
        };
        if let Some(AssistantEvent::Fatal(message)) = AssistantEvent::parse(line, fresh) {
            return Err(CliError::new("assistant", message));
        }
    }
    Err(CliError::new("assistant", failure))
}

/// A node as the agent knows it: its id and its path.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Focus {
    pub id: String,
    pub path: String,
}

/// The user's answer to a `confirm`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConfirmAnswer {
    Allow,
    AllowAll,
    Deny,
}

impl ConfirmAnswer {
    pub fn as_str(self) -> &'static str {
        match self {
            ConfirmAnswer::Allow => "allow",
            ConfirmAnswer::AllowAll => "allow_all",
            ConfirmAnswer::Deny => "deny",
        }
    }
}

/// A line the app sends to the agent (the requests of `main.js serve`), with the fields `AssistantModel.swift`
/// gives each.
#[derive(Clone, Debug, PartialEq)]
pub enum AssistantRequest {
    /// What the user has open in Documents or Files (`DocumentView.json`), or nothing. No key: the shown one.
    View {
        view: Option<Value>,
    },
    /// The email or conversation selected in Emails (`MailSelection.json`), or nothing. No key: the shown one.
    Selected {
        selected: Option<Value>,
    },
    /// Shows the conversation of a node, or of the whole tree (None).
    Open {
        focus: Option<Focus>,
    },
    /// A question; `id` is new for each (a UUID in the Swift).
    Ask {
        key: String,
        id: String,
        text: String,
    },
    Abort {
        key: String,
    },
    /// A fresh conversation; the open one goes into the history.
    New {
        key: String,
    },
    /// An earlier conversation of the node becomes the open one.
    Resume {
        key: String,
        id: i64,
    },
    /// The open conversation goes on about another node (None: the whole tree).
    Transfer {
        key: String,
        to: Option<Focus>,
    },
    /// An earlier conversation out of the history for good.
    Forget {
        key: String,
        id: i64,
    },
    Confirmed {
        id: String,
        answer: ConfirmAnswer,
    },
    /// Asks for the earlier conversations of a node.
    Past {
        key: String,
    },
    /// The text of a document the agent asked for with `extract`, or why it was not read.
    Extracted {
        id: String,
        result: Result<String, String>,
    },
}

impl AssistantRequest {
    /// The request as a JSON object.
    pub fn json(&self) -> Value {
        let focus = |focus: &Option<Focus>| match focus {
            Some(focus) => json!({ "id": focus.id, "path": focus.path }),
            None => Value::Null,
        };
        match self {
            AssistantRequest::View { view } => {
                json!({ "type": "view", "view": view.clone().unwrap_or(Value::Null) })
            }
            AssistantRequest::Selected { selected } => {
                json!({ "type": "selected", "selected": selected.clone().unwrap_or(Value::Null) })
            }
            AssistantRequest::Open { focus: f } => json!({ "type": "open", "focus": focus(f) }),
            AssistantRequest::Ask { key, id, text } => {
                json!({ "type": "ask", "key": key, "id": id, "text": text })
            }
            AssistantRequest::Abort { key } => json!({ "type": "abort", "key": key }),
            AssistantRequest::New { key } => json!({ "type": "new", "key": key }),
            AssistantRequest::Resume { key, id } => {
                json!({ "type": "resume", "key": key, "id": id })
            }
            AssistantRequest::Transfer { key, to } => {
                json!({ "type": "transfer", "key": key, "to": focus(to) })
            }
            AssistantRequest::Forget { key, id } => {
                json!({ "type": "forget", "key": key, "id": id })
            }
            AssistantRequest::Confirmed { id, answer } => {
                json!({ "type": "confirmed", "id": id, "answer": answer.as_str() })
            }
            AssistantRequest::Past { key } => json!({ "type": "past", "key": key }),
            AssistantRequest::Extracted {
                id,
                result: Ok(text),
            } => json!({ "type": "extracted", "id": id, "text": text }),
            AssistantRequest::Extracted {
                id,
                result: Err(error),
            } => {
                json!({ "type": "extracted", "id": id, "error": error })
            }
        }
    }

    /// The request framed as one line.
    pub fn line(&self) -> String {
        frame(&self.json())
    }
}
