//! Port of app/Sources/WorktreeKit/Models.swift (the assistant: the user's prompts and its tools)

use std::collections::HashSet;

use serde::Deserialize;

use crate::text;

/// One of the user's prompts for the assistant, or a built-in start (`prompt list`): a text with a name and a title.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PromptItem {
    pub name: String,
    pub title: String,
    pub text: String,
    /// Where it is kept: "builtin", "app", "collection" (a project collection) or "project".
    pub level: String,
    /// The node that keeps it: its id, title and path.
    #[serde(default)]
    pub node: Option<String>,
    #[serde(default)]
    pub node_title: Option<String>,
    #[serde(default)]
    pub node_path: Option<String>,
    /// A built-in start is for the whole tree ("tree") or for a node ("node"); the user's prompts are for both.
    #[serde(default, rename = "for")]
    pub scope: Option<String>,
    /// Kept at the level that was asked about: it can be changed and removed there.
    pub own: bool,
    /// Switched off, and at which level ("app", or a node's path).
    pub off: bool,
    #[serde(default)]
    pub off_at: Option<String>,
    /// A prompt lower down has its name, so that one is used.
    pub replaced: bool,
    /// Where a prompt of the application or of a project collection is shown: "collection" (a project collection's
    /// list), "project" (a project's). None for a project's own prompt and the built-in ones.
    #[serde(default)]
    pub show: Option<Vec<String>>,
    /// Whether that includes the list that was asked about. One that is not shown replaces nothing there.
    pub shown: bool,
}

impl PromptItem {
    /// The Swift's memberwise `init` with its defaults: no node, no scope, not own, not off, not replaced, no `show`,
    /// shown. (Decoding takes no defaults: `own`, `off`, `replaced` and `shown` must be in the JSON.)
    pub fn new(name: impl Into<String>, title: impl Into<String>, text: impl Into<String>, level: impl Into<String>) -> Self {
        PromptItem {
            name: name.into(),
            title: title.into(),
            text: text.into(),
            level: level.into(),
            node: None,
            node_title: None,
            node_path: None,
            scope: None,
            own: false,
            off: false,
            off_at: None,
            replaced: false,
            show: None,
            shown: true,
        }
    }

    /// "<level>/<node>/<name>".
    pub fn id(&self) -> String {
        format!("{}/{}/{}", self.level, self.node.as_deref().unwrap_or(""), self.name)
    }

    pub fn used(&self) -> bool {
        self.shown && !self.off && !self.replaced
    }

    pub fn shows_in_collections(&self) -> bool {
        self.show.as_ref().is_none_or(|show| show.iter().any(|place| place == "collection"))
    }

    pub fn shows_in_projects(&self) -> bool {
        self.show.as_ref().is_none_or(|show| show.iter().any(|place| place == "project"))
    }

    /// "Built-in", "Application", or the title of the node that keeps it.
    pub fn source(&self) -> String {
        match self.level.as_str() {
            "builtin" => "Built-in".to_string(),
            "app" => "Application".to_string(),
            _ => self.node_title.clone().or_else(|| self.node_path.clone()).unwrap_or_else(|| self.level.clone()),
        }
    }
}

/// The answer of `assistant tools` (and of `assistant disable / enable`): every tool of the assistant, the ones the
/// user switched off too (P-213).
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct AssistantTools {
    pub tools: Vec<AssistantTool>,
    /// The names of the tools that are off.
    pub off: Vec<String>,
    /// Names in the saved list that are no tool of this assistant.
    pub unknown: Vec<String>,
}

/// `AssistantTools.Tool`
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct AssistantTool {
    pub name: String,
    pub group: String,
    /// What the model is told about the tool.
    pub description: String,
    /// Whether it changes anything (a tool that only reads does not).
    pub changes: bool,
    pub off: bool,
}

impl AssistantTool {
    pub fn id(&self) -> &str {
        &self.name
    }

    /// The first sentence of the description, for a row.
    pub fn summary(&self) -> String {
        match self.description.find(". ") {
            Some(end) => format!("{}.", &self.description[..end]),
            None => self.description.clone(),
        }
    }
}

/// A group of tools, as `groups(matching:)` gives it (the Swift's `(title:, tools:)`).
#[derive(Debug, Clone, PartialEq)]
pub struct ToolGroup {
    pub title: String,
    pub tools: Vec<AssistantTool>,
}

/// What `change(to:)` says to switch (the Swift's `(disable:, enable:)`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToolChange {
    pub disable: Vec<String>,
    pub enable: Vec<String>,
}

impl AssistantTools {
    /// The tools by group, in the order the assistant gives them; with a search text, those whose name (also with
    /// spaces for "_"), group or description holds it, case set aside.
    pub fn groups(&self, search: &str) -> Vec<ToolGroup> {
        let wanted = text::lowercased(text::trim_whitespaces(search));
        let mut groups: Vec<ToolGroup> = Vec::new();
        for tool in &self.tools {
            let spaced = tool.name.replace('_', " ");
            let holds = [tool.name.as_str(), spaced.as_str(), tool.group.as_str(), tool.description.as_str()]
                .iter()
                .any(|field| text::lowercased(field).contains(&wanted));
            if !wanted.is_empty() && !holds {
                continue;
            }
            match groups.iter_mut().find(|group| group.title == tool.group) {
                Some(group) => group.tools.push(tool.clone()),
                None => groups.push(ToolGroup { title: tool.group.clone(), tools: vec![tool.clone()] }),
            }
        }
        groups
    }

    /// What to switch so that exactly `wanted` are off, in the tools' order.
    pub fn change(&self, wanted: &HashSet<String>) -> ToolChange {
        ToolChange {
            disable: self.tools.iter().filter(|t| !t.off && wanted.contains(&t.name)).map(|t| t.name.clone()).collect(),
            enable: self.tools.iter().filter(|t| t.off && !wanted.contains(&t.name)).map(|t| t.name.clone()).collect(),
        }
    }
}

/// The answer of `prompt list` (and of every `prompt` command): every prompt that reaches a level, none left out.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct PromptList {
    /// "app", "collection" or "project".
    pub level: String,
    #[serde(default)]
    pub node: Option<String>,
    #[serde(default)]
    pub path: Option<String>,
    #[serde(default)]
    pub title: Option<String>,
    pub prompts: Vec<PromptItem>,
    /// The names switched off at this level itself.
    pub off: Vec<String>,
}

impl PromptList {
    /// The prompts the assistant offers: in use, and for a node or for the whole tree.
    pub fn offered(&self, for_node: bool) -> Vec<PromptItem> {
        let wanted = if for_node { "node" } else { "tree" };
        self.prompts
            .iter()
            .filter(|prompt| prompt.used() && prompt.scope.as_deref().is_none_or(|scope| scope == wanted))
            .cloned()
            .collect()
    }

    /// The prompts kept at this level.
    pub fn own(&self) -> Vec<PromptItem> {
        self.prompts.iter().filter(|prompt| prompt.own).cloned().collect()
    }

    /// The prompts that come from above and are shown in this kind of list, the ones a prompt of this level replaced
    /// too.
    pub fn inherited(&self) -> Vec<PromptItem> {
        self.prompts.iter().filter(|prompt| !prompt.own && prompt.shown).cloned().collect()
    }

    /// Whether the prompt was switched off at this very level (so it can be switched on here).
    pub fn switched_off_here(&self, prompt: &PromptItem) -> bool {
        let here = if self.level == "app" { Some("app") } else { self.path.as_deref() };
        prompt.off && prompt.off_at.as_deref() == here
    }
}
