//! Port of src/errors.ts.
//!
//! Every failure the command line reports carries a kind; `usage` exits with 2, everything else with 1.

use std::fmt;

#[derive(Debug, Clone, PartialEq)]
pub struct Error {
    pub kind: String,
    pub message: String,
}

pub type Result<T> = std::result::Result<T, Error>;

impl Error {
    pub fn new(kind: &str, message: impl Into<String>) -> Self {
        Error { kind: kind.to_string(), message: message.into() }
    }

    /// Upstream's `ConfigError`.
    pub fn config(message: impl Into<String>) -> Self {
        Error::new("config", message)
    }

    /// Upstream's `UsageError`.
    pub fn usage(message: impl Into<String>) -> Self {
        Error::new("usage", message)
    }

    pub fn not_found(message: impl Into<String>) -> Self {
        Error::new("not-found", message)
    }

    pub fn conflict(message: impl Into<String>) -> Self {
        Error::new("conflict", message)
    }

    /// What upstream reports for an error that is not one of its own (a failed file operation, for one).
    pub fn internal(message: impl Into<String>) -> Self {
        Error::new("internal", message)
    }

    /// A command of upstream that this program does not have yet (docs/plans/plan-001-port-to-rust.md).
    pub fn not_ported(command: &str) -> Self {
        Error::new("not-ported", format!("\"{command}\" is not ported to {} yet.", crate::brand::EXECUTABLE))
    }

    /// The exit code of the command line.
    pub fn exit_code(&self) -> i32 {
        if self.kind == "usage" { 2 } else { 1 }
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for Error {}

impl From<std::io::Error> for Error {
    fn from(error: std::io::Error) -> Self {
        Error::internal(error.to_string())
    }
}
