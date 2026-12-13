//! Port of app/Sources/WorktreeKit/Shortcuts.swift

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::str::FromStr;

use unicode_segmentation::UnicodeSegmentation;

/// The modifiers of a key combination. Declared in the order of Swift's `Modifier.allCases`
/// (control, option, shift, cmd), which is also the order of the text and display forms.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Modifier {
    Control,
    Option,
    Shift,
    Cmd,
}

impl Modifier {
    /// Every modifier, in Swift's `allCases` order.
    pub const ALL: [Modifier; 4] = [Modifier::Control, Modifier::Option, Modifier::Shift, Modifier::Cmd];

    /// The name kept in the text form ("control", "option", "shift", "cmd").
    pub fn raw_value(self) -> &'static str {
        match self {
            Modifier::Control => "control",
            Modifier::Option => "option",
            Modifier::Shift => "shift",
            Modifier::Cmd => "cmd",
        }
    }

    pub fn symbol(self) -> &'static str {
        match self {
            Modifier::Control => "⌃",
            Modifier::Option => "⌥",
            Modifier::Shift => "⇧",
            Modifier::Cmd => "⌘",
        }
    }
}

/// A key combination: a key (one character, or a named key such as "return" or "up") and its modifiers.
/// Its text form, kept in the app's preferences, is "cmd+shift+r". After M365Mail's `KeyShortcut`.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct KeyShortcut {
    key: String,
    modifiers: BTreeSet<Modifier>,
}

/// Named keys with the symbol the menus show.
pub const NAMED_KEYS: [(&str, &str); 14] = [
    ("return", "↩"),
    ("delete", "⌫"),
    ("deleteForward", "⌦"),
    ("escape", "⎋"),
    ("tab", "⇥"),
    ("space", "Space"),
    ("up", "↑"),
    ("down", "↓"),
    ("left", "←"),
    ("right", "→"),
    ("home", "↖"),
    ("end", "↘"),
    ("pageUp", "⇞"),
    ("pageDown", "⇟"),
];

/// The number of characters (grapheme clusters) of a text, as Swift's `String.count`.
fn character_count(text: &str) -> usize {
    text.graphemes(true).count()
}

/// Foundation's `CharacterSet.whitespaces` (printed by the Swift): the Unicode category Zs, the tab, and U+200B.
fn is_swift_whitespace(c: char) -> bool {
    matches!(
        c,
        '\u{0009}' | '\u{0020}' | '\u{00A0}' | '\u{1680}' | '\u{2000}'..='\u{200B}' | '\u{202F}' | '\u{205F}' | '\u{3000}'
    )
}

/// `trimmingCharacters(in: .whitespaces)`.
fn trim_whitespaces(text: &str) -> &str {
    text.trim_matches(is_swift_whitespace)
}

impl KeyShortcut {
    /// A key of one character is kept in lower case.
    pub fn new(key: &str, modifiers: impl IntoIterator<Item = Modifier>) -> Self {
        let key = if character_count(key) == 1 { key.to_lowercase() } else { key.to_string() };
        KeyShortcut { key, modifiers: modifiers.into_iter().collect() }
    }

    pub fn key(&self) -> &str {
        &self.key
    }

    pub fn modifiers(&self) -> &BTreeSet<Modifier> {
        &self.modifiers
    }

    /// Reads "cmd+shift+r", "⇧⌘R", "option+cmd+down".
    pub fn parse(text: &str) -> Result<Self, ShortcutError> {
        let invalid = || ShortcutError::Invalid(text.to_string());
        let mut rest: &str = trim_whitespaces(text);
        let mut modifiers = BTreeSet::new();
        while let Some(first) = rest.graphemes(true).next() {
            let Some(modifier) = Modifier::ALL.into_iter().find(|m| m.symbol() == first) else { break };
            modifiers.insert(modifier);
            rest = &rest[first.len()..];
        }
        // Split on the character "+", keeping empty parts.
        let mut parts: Vec<String> = Vec::new();
        let mut current = String::new();
        let characters: Vec<&str> = rest.graphemes(true).collect();
        for character in &characters {
            if *character == "+" {
                parts.push(std::mem::take(&mut current));
            } else {
                current.push_str(character);
            }
        }
        parts.push(current);
        let mut parts: Vec<String> = parts.iter().map(|p| trim_whitespaces(p).to_string()).collect();
        let ends_with_two_plus = characters.len() >= 2 && characters[characters.len() - 2..] == ["+", "+"];
        if ends_with_two_plus || rest == "+" {
            // The "+" key itself.
            parts.truncate(parts.len().saturating_sub(2));
            parts.push("+".to_string());
        }
        let key_part = match parts.last() {
            Some(last) if !last.is_empty() => last.clone(),
            _ => return Err(invalid()),
        };
        for name in &parts[..parts.len() - 1] {
            match name.to_lowercase().as_str() {
                "cmd" | "command" => modifiers.insert(Modifier::Cmd),
                "shift" => modifiers.insert(Modifier::Shift),
                "option" | "opt" | "alt" => modifiers.insert(Modifier::Option),
                "control" | "ctrl" => modifiers.insert(Modifier::Control),
                _ => return Err(invalid()),
            };
        }
        if character_count(&key_part) == 1 {
            Ok(KeyShortcut::new(&key_part, modifiers))
        } else if let Some((name, _)) = NAMED_KEYS
            .iter()
            .find(|(name, symbol)| name.to_lowercase() == key_part.to_lowercase() || *symbol == key_part)
        {
            Ok(KeyShortcut::new(name, modifiers))
        } else {
            Err(invalid())
        }
    }

    /// "cmd+shift+r": the form that is kept.
    pub fn text(&self) -> String {
        let mut parts: Vec<&str> = self.modifiers.iter().map(|m| m.raw_value()).collect();
        parts.push(&self.key);
        parts.join("+")
    }

    /// "⇧⌘R": the form the menus show.
    pub fn display(&self) -> String {
        let key_text = NAMED_KEYS
            .iter()
            .find(|(name, _)| *name == self.key)
            .map(|(_, symbol)| symbol.to_string())
            .unwrap_or_else(|| self.key.to_uppercase());
        let mut out: String = self.modifiers.iter().map(|m| m.symbol()).collect();
        out.push_str(&key_text);
        out
    }
}

impl FromStr for KeyShortcut {
    type Err = ShortcutError;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        KeyShortcut::parse(text)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ShortcutError {
    Invalid(String),
    NeedsModifier(String),
    Conflict(String, Vec<String>),
}

impl fmt::Display for ShortcutError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ShortcutError::Invalid(text) => write!(
                f,
                "\"{text}\" is not a hot key. Write it as modifiers and a key, e.g. cmd+shift+r or ⇧⌘R."
            ),
            ShortcutError::NeedsModifier(display) => {
                write!(f, "{display} has no ⌘ or ⌃: a hot key needs one, or it would fire while you type.")
            }
            ShortcutError::Conflict(display, others) => write!(
                f,
                "{display} is already used by {}. Choose another, or change that one first.",
                others.join(", ")
            ),
        }
    }
}

impl std::error::Error for ShortcutError {}

/// The parts of the Hot Keys page.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ShortcutGroup {
    Windows,
    Tree,
    Node,
    Sections,
    Assistant,
}

impl ShortcutGroup {
    pub const ALL: [ShortcutGroup; 5] =
        [ShortcutGroup::Windows, ShortcutGroup::Tree, ShortcutGroup::Node, ShortcutGroup::Sections, ShortcutGroup::Assistant];

    pub fn raw_value(self) -> &'static str {
        match self {
            ShortcutGroup::Windows => "windows",
            ShortcutGroup::Tree => "tree",
            ShortcutGroup::Node => "node",
            ShortcutGroup::Sections => "sections",
            ShortcutGroup::Assistant => "assistant",
        }
    }

    pub fn from_raw_value(raw: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|g| g.raw_value() == raw)
    }

    pub fn title(self) -> &'static str {
        match self {
            ShortcutGroup::Windows => "Windows and view",
            ShortcutGroup::Tree => "Project Explorer",
            ShortcutGroup::Node => "Selected node",
            ShortcutGroup::Sections => "Sections of a node",
            ShortcutGroup::Assistant => "Assistant",
        }
    }
}

/// Every operation of the app that can have a hot key, with its default (REQ-173). The defaults follow M365Mail's
/// where the two apps have the same kind of operation. An operation may have no default: the user gives it one.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ShortcutAction {
    // Windows and view
    NewWindow,
    OpenInNewWindow,
    ToggleSidebar,
    Search,
    ShowHidden,
    Refresh,
    // Tree
    NewNode,
    NewTopNode,
    OpenTree,
    AddTopFolders,
    AddFoldersInside,
    AddExistingFolders,
    UpdateFromFolders,
    PreviousNode,
    NextNode,
    // Selected node
    Rename,
    MoveNode,
    MoveUp,
    MoveDown,
    ToHistory,
    HideNode,
    MoveToTrash,
    ShowInFinder,
    OpenInCmux,
    OpenClaude,
    IncludeSubnodes,
    ProjectSettings,
    AddNote,
    AddEmails,
    LinkMeeting,
    AddReference,
    // Sections of a node
    Notes,
    Files,
    Documents,
    Meetings,
    Emails,
    Attachments,
    References,
    Workstreams,
    Story,
    // Assistant
    ToggleAssistant,
    AssistantWindow,
    NewConversation,
    StopAnswer,
    AssistantTasks,
    AssistantHistory,
    AssistantActivity,
}

impl ShortcutAction {
    /// Every operation, in Swift's `allCases` order.
    pub const ALL: [ShortcutAction; 47] = {
        use ShortcutAction::*;
        [
            NewWindow, OpenInNewWindow, ToggleSidebar, Search, ShowHidden, Refresh,
            NewNode, NewTopNode, OpenTree, AddTopFolders, AddFoldersInside, AddExistingFolders, UpdateFromFolders,
            PreviousNode, NextNode,
            Rename, MoveNode, MoveUp, MoveDown, ToHistory, HideNode, MoveToTrash,
            ShowInFinder, OpenInCmux, OpenClaude, IncludeSubnodes, ProjectSettings,
            AddNote, AddEmails, LinkMeeting, AddReference,
            Notes, Files, Documents, Meetings, Emails, Attachments, References, Workstreams, Story,
            ToggleAssistant, AssistantWindow, NewConversation, StopAnswer, AssistantTasks, AssistantHistory, AssistantActivity,
        ]
    };

    /// The Swift case name, which is the key kept in `ShortcutMap::custom`.
    pub fn raw_value(self) -> &'static str {
        use ShortcutAction::*;
        match self {
            NewWindow => "newWindow",
            OpenInNewWindow => "openInNewWindow",
            ToggleSidebar => "toggleSidebar",
            Search => "search",
            ShowHidden => "showHidden",
            Refresh => "refresh",
            NewNode => "newNode",
            NewTopNode => "newTopNode",
            OpenTree => "openTree",
            AddTopFolders => "addTopFolders",
            AddFoldersInside => "addFoldersInside",
            AddExistingFolders => "addExistingFolders",
            UpdateFromFolders => "updateFromFolders",
            PreviousNode => "previousNode",
            NextNode => "nextNode",
            Rename => "rename",
            MoveNode => "moveNode",
            MoveUp => "moveUp",
            MoveDown => "moveDown",
            ToHistory => "toHistory",
            HideNode => "hideNode",
            MoveToTrash => "moveToTrash",
            ShowInFinder => "showInFinder",
            OpenInCmux => "openInCmux",
            OpenClaude => "openClaude",
            IncludeSubnodes => "includeSubnodes",
            ProjectSettings => "projectSettings",
            AddNote => "addNote",
            AddEmails => "addEmails",
            LinkMeeting => "linkMeeting",
            AddReference => "addReference",
            Notes => "notes",
            Files => "files",
            Documents => "documents",
            Meetings => "meetings",
            Emails => "emails",
            Attachments => "attachments",
            References => "references",
            Workstreams => "workstreams",
            Story => "story",
            ToggleAssistant => "toggleAssistant",
            AssistantWindow => "assistantWindow",
            NewConversation => "newConversation",
            StopAnswer => "stopAnswer",
            AssistantTasks => "assistantTasks",
            AssistantHistory => "assistantHistory",
            AssistantActivity => "assistantActivity",
        }
    }

    /// `ShortcutAction(rawValue:)`.
    pub fn from_raw_value(raw: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|a| a.raw_value() == raw)
    }

    pub fn id(self) -> &'static str {
        self.raw_value()
    }

    pub fn title(self) -> &'static str {
        use ShortcutAction::*;
        match self {
            NewWindow => "New Window",
            OpenInNewWindow => "Open the Selected Node in a New Window",
            ToggleSidebar => "Show / Hide Project Explorer",
            Search => "Search the Tree",
            ShowHidden => "Show Hidden Items",
            Refresh => "Refresh",
            NewNode => "New Node…",
            NewTopNode => "New Project Collection…",
            OpenTree => "Open Tree Folder…",
            AddTopFolders => "Add Project Collections From Disk…",
            AddFoldersInside => "Add Folders Inside the Selected Node…",
            AddExistingFolders => "Add Existing Folders…",
            UpdateFromFolders => "Update From Its Folders",
            PreviousNode => "Previous Node",
            NextNode => "Next Node",
            Rename => "Rename…",
            MoveNode => "Move…",
            MoveUp => "Move Up",
            MoveDown => "Move Down",
            ToHistory => "Move to History / Back",
            HideNode => "Hide / Show Again",
            MoveToTrash => "Move to Trash…",
            ShowInFinder => "Show in Finder",
            OpenInCmux => "Open in cmux",
            OpenClaude => "Open Claude Code Here",
            IncludeSubnodes => "Include Nodes Inside",
            ProjectSettings => "Project Settings…",
            AddNote => "Add Note (while writing one)",
            AddEmails => "Add Emails…",
            LinkMeeting => "Link Meeting…",
            AddReference => "Add Reference…",
            Notes => "Notes",
            Files => "Files",
            Documents => "Documents",
            Meetings => "Meetings",
            Emails => "Emails",
            Attachments => "Attachments",
            References => "References",
            Workstreams => "Workstreams",
            Story => "Project Narrative",
            ToggleAssistant => "Show / Hide Assistant",
            AssistantWindow => "Assistant in Its Own Window / Back",
            NewConversation => "New Conversation",
            StopAnswer => "Stop the Answer",
            AssistantTasks => "Tasks in Progress",
            AssistantHistory => "Earlier Conversations",
            AssistantActivity => "Activity / Conversation",
        }
    }

    pub fn group(self) -> ShortcutGroup {
        use ShortcutAction::*;
        match self {
            NewWindow | OpenInNewWindow | ToggleSidebar | Search | ShowHidden | Refresh => ShortcutGroup::Windows,
            NewNode | NewTopNode | OpenTree | AddTopFolders | AddFoldersInside | AddExistingFolders | UpdateFromFolders
            | PreviousNode | NextNode => ShortcutGroup::Tree,
            Rename | MoveNode | MoveUp | MoveDown | ToHistory | HideNode | MoveToTrash | ShowInFinder | OpenInCmux
            | OpenClaude | IncludeSubnodes | ProjectSettings | AddNote | AddEmails | LinkMeeting | AddReference => {
                ShortcutGroup::Node
            }
            Notes | Files | Documents | Meetings | Emails | Attachments | References | Workstreams | Story => {
                ShortcutGroup::Sections
            }
            ToggleAssistant | AssistantWindow | NewConversation | StopAnswer | AssistantTasks | AssistantHistory
            | AssistantActivity => ShortcutGroup::Assistant,
        }
    }

    /// The key the operation has until the user gives it another; `None`: none.
    pub fn default_shortcut(self) -> Option<KeyShortcut> {
        use Modifier::{Cmd, Control, Option as Opt, Shift};
        use ShortcutAction::*;
        let k = |key: &str, modifiers: &[Modifier]| Some(KeyShortcut::new(key, modifiers.iter().copied()));
        match self {
            // As in M365Mail: New Mail Window, Open in New Window, Show / Hide Project Explorer.
            NewWindow => k("n", &[Cmd, Opt]),
            OpenInNewWindow => k("o", &[Cmd]),
            ToggleSidebar => k("b", &[Cmd]),
            Search => k("f", &[Cmd]),
            ShowHidden => k(".", &[Cmd, Shift]),
            Refresh => k("r", &[Cmd]),
            // As M365Mail's New Message.
            NewNode => k("n", &[Cmd]),
            NewTopNode => k("n", &[Cmd, Shift]),
            OpenTree => k("o", &[Cmd, Shift, Opt]),
            AddTopFolders => k("o", &[Cmd, Opt]),
            AddFoldersInside => k("o", &[Cmd, Control]),
            AddExistingFolders => k("o", &[Cmd, Shift]),
            UpdateFromFolders => k("r", &[Cmd, Shift]),
            // As M365Mail's Previous / Next Email.
            PreviousNode => k("[", &[Cmd]),
            NextNode => k("]", &[Cmd]),
            Rename => k("r", &[Cmd, Control]),
            // As M365Mail's Move to Folder… and Delete.
            MoveNode => k("m", &[Cmd, Shift]),
            MoveUp => k("up", &[Cmd, Control]),
            MoveDown => k("down", &[Cmd, Control]),
            ToHistory => k("h", &[Cmd, Control]),
            HideNode => k("h", &[Cmd, Shift]),
            MoveToTrash => k("delete", &[Cmd]),
            ShowInFinder => k("f", &[Cmd, Shift]),
            OpenInCmux => k("t", &[Cmd, Shift]),
            OpenClaude => k("c", &[Cmd, Control]),
            IncludeSubnodes => k("i", &[Cmd, Opt]),
            ProjectSettings => k(",", &[Cmd, Shift]),
            // As M365Mail's Send.
            AddNote => k("return", &[Cmd]),
            AddEmails => k("e", &[Cmd, Shift]),
            LinkMeeting | AddReference => None,
            Notes => k("1", &[Cmd]),
            Files => k("2", &[Cmd]),
            Documents => k("3", &[Cmd]),
            Meetings => k("4", &[Cmd]),
            Emails => k("5", &[Cmd]),
            Attachments => k("6", &[Cmd]),
            References => k("7", &[Cmd]),
            Workstreams => k("8", &[Cmd]),
            Story => k("9", &[Cmd]),
            // As M365Mail's Agents Window.
            ToggleAssistant => k("a", &[Cmd, Shift]),
            AssistantWindow => k("a", &[Cmd, Opt]),
            NewConversation => k("n", &[Cmd, Control]),
            StopAnswer => k(".", &[Cmd]),
            AssistantTasks => k("k", &[Cmd, Shift]),
            AssistantHistory => k("y", &[Cmd, Shift]),
            AssistantActivity => k("l", &[Cmd, Shift]),
        }
    }
}

/// Keys that are not the app's to give: the system's and the standard editing keys. Listed on the Hot Keys page;
/// no operation can take one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FixedShortcut {
    pub title: String,
    pub shortcut: KeyShortcut,
}

impl FixedShortcut {
    pub fn id(&self) -> String {
        format!("{}{}", self.title, self.shortcut.text())
    }

    /// Every fixed key, in the Swift order.
    pub fn all() -> Vec<FixedShortcut> {
        use Modifier::{Cmd, Control, Option as Opt, Shift};
        let f = |title: &str, key: &str, modifiers: &[Modifier]| FixedShortcut {
            title: title.to_string(),
            shortcut: KeyShortcut::new(key, modifiers.iter().copied()),
        };
        vec![
            f("Settings (system)", ",", &[Cmd]),
            f("Quit (system)", "q", &[Cmd]),
            f("Close Window (system)", "w", &[Cmd]),
            f("Hide (system)", "h", &[Cmd]),
            f("Hide Others (system)", "h", &[Cmd, Opt]),
            f("Minimize (system)", "m", &[Cmd]),
            f("Switch App (system)", "tab", &[Cmd]),
            f("Full Screen (system)", "f", &[Cmd, Control]),
            f("Cut (system)", "x", &[Cmd]),
            f("Copy (system)", "c", &[Cmd]),
            f("Paste (system)", "v", &[Cmd]),
            f("Select All (system)", "a", &[Cmd]),
            f("Undo (system)", "z", &[Cmd]),
            f("Redo (system)", "z", &[Cmd, Shift]),
        ]
    }
}

/// The hot keys in effect: the defaults and the user's changes. Pure: `custom` holds only the changed operations,
/// as "cmd+shift+r" or "none" (the user took the key away), and is what the app keeps in its preferences.
/// After M365Mail's `ShortcutStore`; here every operation works in the main window, so any two can conflict.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ShortcutMap {
    custom: BTreeMap<String, String>,
}

impl ShortcutMap {
    pub const PREFERENCES_KEY: &'static str = "shortcuts.custom";

    pub fn new(custom: BTreeMap<String, String>) -> Self {
        ShortcutMap { custom }
    }

    /// The user's changes, by the operation's raw value.
    pub fn custom(&self) -> &BTreeMap<String, String> {
        &self.custom
    }

    /// The key in effect; `None` when the operation has none (no default, taken away, or a kept value that no
    /// longer reads).
    pub fn shortcut(&self, action: ShortcutAction) -> Option<KeyShortcut> {
        let Some(text) = self.custom.get(action.raw_value()) else { return action.default_shortcut() };
        if text == "none" {
            return None;
        }
        KeyShortcut::parse(text).ok()
    }

    pub fn is_customized(&self, action: ShortcutAction) -> bool {
        self.custom.contains_key(action.raw_value())
    }

    /// "⇧⌘M", or "" when the operation has no key: for help texts.
    pub fn display(&self, action: ShortcutAction) -> String {
        self.shortcut(action).map(|s| s.display()).unwrap_or_default()
    }

    /// Who already has `shortcut`, were it given to `action`: other operations and the fixed keys.
    pub fn conflicts(&self, action: ShortcutAction, shortcut: &KeyShortcut) -> Vec<String> {
        let mut found: Vec<String> = ShortcutAction::ALL
            .into_iter()
            .filter(|other| *other != action && self.shortcut(*other).as_ref() == Some(shortcut))
            .map(|other| other.title().to_string())
            .collect();
        found.extend(FixedShortcut::all().into_iter().filter(|f| &f.shortcut == shortcut).map(|f| f.title));
        found
    }

    /// Gives `action` a key after checking it; `None` takes its key away. Nothing changes when it fails.
    pub fn set(&mut self, action: ShortcutAction, shortcut: Option<KeyShortcut>) -> Result<(), ShortcutError> {
        if let Some(shortcut) = &shortcut {
            if !(shortcut.modifiers.contains(&Modifier::Cmd) || shortcut.modifiers.contains(&Modifier::Control)) {
                return Err(ShortcutError::NeedsModifier(shortcut.display()));
            }
            let clashes = self.conflicts(action, shortcut);
            if !clashes.is_empty() {
                return Err(ShortcutError::Conflict(shortcut.display(), clashes));
            }
        }
        if shortcut == action.default_shortcut() {
            self.custom.remove(action.raw_value());
        } else {
            let value = shortcut.map(|s| s.text()).unwrap_or_else(|| "none".to_string());
            self.custom.insert(action.raw_value().to_string(), value);
        }
        Ok(())
    }

    /// Back to the defaults: the given operations, or all (`None`). Refuses, changing nothing, when a default that
    /// comes back is a key the user gave to another operation.
    pub fn reset(&mut self, actions: Option<&[ShortcutAction]>) -> Result<(), ShortcutError> {
        let targets: &[ShortcutAction] = actions.unwrap_or(&ShortcutAction::ALL);
        let mut changed = self.clone();
        for action in targets {
            changed.custom.remove(action.raw_value());
        }
        for action in targets {
            let Some(restored) = action.default_shortcut() else { continue };
            let clashes = changed.conflicts(*action, &restored);
            if !clashes.is_empty() {
                return Err(ShortcutError::Conflict(
                    format!("{} (the default of {})", restored.display(), action.title()),
                    clashes,
                ));
            }
        }
        *self = changed;
        Ok(())
    }
}
