//! The names of this program. Everything else is upstream's (docs/design/project-design.md, section 3.5).

/// The command (upstream: `worktree`).
pub const EXECUTABLE: &str = "worktrail";
/// The start of every setting's name (upstream: `WORKTREE_`).
pub const ENV_PREFIX: &str = "WORKTRAIL_";
/// The folder under `~/.tool-agents/` (upstream: `worktree`).
pub const CONFIG_FOLDER: &str = "worktrail";
/// The version of upstream that is reproduced.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// A setting's name: `env("ROOT")` is `WORKTRAIL_ROOT`.
pub fn env(name: &str) -> String {
    format!("{ENV_PREFIX}{name}")
}
