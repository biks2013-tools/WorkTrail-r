//! The core of WorkTrail-r: the tree on disk and every rule about it. No user interface, no async runtime and no
//! terminal output (docs/design/project-design.md, section 3).
//!
//! The only door for a command line, an assistant or a user interface is [`ops`]. The domain modules are ports of
//! upstream's files (`../worktree/src/*.ts`), one module per file, and are not visible outside this crate.

pub mod brand;
pub mod config;
pub mod errors;
pub mod ops;
pub mod ports;
pub mod web_port;

pub(crate) mod annotations;
pub(crate) mod attachment_review;
pub(crate) mod archives;
pub(crate) mod bring_in;
pub(crate) mod content;
pub(crate) mod decks;
pub(crate) mod disclaimers;
pub(crate) mod documents;
pub(crate) mod emails;
pub(crate) mod files;
pub(crate) mod hash;
pub(crate) mod json;
pub(crate) mod lineage;
pub(crate) mod mail_folders;
pub(crate) mod mailbox_folder;
pub(crate) mod meetings;
pub(crate) mod outgoing;
pub(crate) mod page_pictures;
pub(crate) mod page_text;
pub(crate) mod paths;
pub(crate) mod pictures;
pub(crate) mod dates;
pub(crate) mod prompts;
pub(crate) mod render;
pub(crate) mod search;
pub(crate) mod settings;
pub(crate) mod skills;
pub(crate) mod store;
pub(crate) mod story;
pub(crate) mod story_page;
pub(crate) mod text;
pub(crate) mod trash;
pub(crate) mod version_changes;
pub(crate) mod web;
pub(crate) mod work;
pub(crate) mod workstream_page;
pub(crate) mod workstreams;

pub use errors::{Error, Result};

/// What a command line needs of the tree's own rules to read its arguments (`--kind`).
pub use store::{KINDS, parse_kind};
