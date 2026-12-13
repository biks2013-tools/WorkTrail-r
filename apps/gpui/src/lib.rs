//! The GPUI application: drawing only. Everything it decides is `worktrail-view`'s; everything it reads or changes
//! goes through commands run in process (`engine`). Design: docs/design/project-design.md, sections 5 and 7.

pub mod addemail;
pub mod assistant;
pub mod adopt;
pub mod engine;
mod forms;
pub mod icons;
pub mod keys;
pub mod markdown;
mod clean;
pub mod lists;
mod mail;
mod mailtab;
pub mod models;
pub mod owned;
pub mod looks;
pub mod settings;
pub mod page;
mod pagebar;
pub mod prompts;
pub mod shell;
pub mod start;
mod tabs;
pub mod tools;
