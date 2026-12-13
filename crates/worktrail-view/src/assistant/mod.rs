//! Port of app/Sources/WorktreeKit/Assistant.swift, in parts:
//! `settings` (`AssistantChoice`, `AssistantSettings`, `AssistantCatalog`, `ModelTest`),
//! `events` (`PastConversation`, `AssistantEvent`, `AssistantLine`), `health` (`TaskHealth`),
//! `extract` (`DocumentExtractor`, the decision only) and `process` (the pure parts of `AssistantProcess` and
//! the requests the app sends).

pub mod events;
pub mod extract;
pub mod health;
pub mod process;
pub mod settings;
pub mod talks;

pub use events::{AssistantEvent, AssistantLine, HistoryItem, PastConversation};
pub use extract::{CliError, DocumentReader, ExtractError, PdfOpening, extract, path_extension};
pub use health::TaskHealth;
pub use process::{AssistantRequest, ConfirmAnswer, Focus, LastError, LineBuffer, Transport};
pub use settings::{
    AssistantCatalog, AssistantChoice, AssistantSettings, CatalogField, CatalogModel,
    CatalogProvider, ConfigError, ModelTest,
};
