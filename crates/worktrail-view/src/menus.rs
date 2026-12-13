//! The menu bar of the application, as the Swift app's `WorktreeCommands` draws it for the window in front: which
//! menus, which items in what order, their titles (they name the selected node) and whether each can be used. Pure:
//! the application draws it, and refuses an operation whose item is disabled, whether asked by the menu or by its key.

use crate::shortcuts::ShortcutAction;

/// What the menus depend on, of the main window in front.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MenuState {
    /// No tree to show yet: the settings are wrong, or the tree's folder has no marker (`unready` of the Swift app).
    pub unready: bool,
    /// The tree's folder is not set.
    pub needs_root: bool,
    /// The settings could not be read.
    pub config_error: bool,
    pub selected: Option<SelectedNode>,
    /// Search results are shown in the node's place.
    pub searching: bool,
    pub show_hidden: bool,
    pub include_subnodes: bool,
    /// The assistant is shown in its own window (else in the panel, or hidden).
    pub assistant_in_window: bool,
    pub assistant_in_panel: bool,
    /// The assistant, when it is shown for this window: ready, and answering.
    pub assistant: Option<AssistantState>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct SelectedNode {
    pub title: String,
    /// A project collection whose folder is outside the tree's: it is never moved or trashed.
    pub external: bool,
    pub archived: bool,
    pub hidden: bool,
    /// A project collection (a root of the tree).
    pub collection: bool,
    pub can_move_up: bool,
    pub can_move_down: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct AssistantState {
    pub ready: bool,
    pub running: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub enum MenuEntry {
    Item { action: ShortcutAction, title: String, enabled: bool, checked: bool },
    Separator,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Menu {
    pub name: &'static str,
    pub entries: Vec<MenuEntry>,
}

impl MenuState {
    /// The selected node, when the window shows the tree.
    fn item(&self) -> Option<&SelectedNode> {
        if self.unready { None } else { self.selected.as_ref() }
    }

    /// Whether the operation can be used now, by its menu item or its key.
    pub fn enabled(&self, action: ShortcutAction) -> bool {
        use ShortcutAction::*;
        let item = self.item();
        let tree = !self.unready && !self.needs_root;
        match action {
            NewWindow | ShowHidden | Refresh => true,
            ToggleSidebar | Search | UpdateFromFolders | ToggleAssistant | AssistantWindow => tree,
            OpenInNewWindow | AddFoldersInside => self.selected.is_some(),
            NewNode | NewTopNode | PreviousNode | NextNode => !self.unready,
            OpenTree => !self.config_error,
            AddTopFolders | AddExistingFolders => !self.config_error && !self.needs_root,
            Notes | Files | Documents | Meetings | Emails | Attachments | References | Workstreams | Story => item.is_some() && !self.searching,
            IncludeSubnodes | Rename | ToHistory | HideNode | ShowInFinder | OpenInCmux | OpenClaude | AddEmails | LinkMeeting | AddReference | ProjectSettings | AddNote => item.is_some(),
            MoveNode | MoveToTrash => item.is_some_and(|item| !item.external),
            MoveUp => item.is_some_and(|item| item.can_move_up),
            MoveDown => item.is_some_and(|item| item.can_move_down),
            NewConversation => self.assistant.is_some_and(|assistant| assistant.ready && !assistant.running),
            StopAnswer => self.assistant.is_some_and(|assistant| assistant.running),
            AssistantTasks | AssistantActivity => self.assistant.is_some(),
            AssistantHistory => self.assistant.is_some_and(|assistant| assistant.ready),
        }
    }

    /// The title of the operation's item: it names the selected node where the Swift app's does.
    pub fn title(&self, action: ShortcutAction) -> String {
        use ShortcutAction::*;
        let named = |with: &dyn Fn(&str) -> String, otherwise: &str| self.selected.as_ref().map_or(otherwise.to_string(), |item| with(&item.title));
        match action {
            OpenInNewWindow => named(&|title| format!("Open “{title}” in a New Window"), "Open the Selected Node in a New Window"),
            AddFoldersInside => named(&|title| format!("Add Folders Inside “{title}”…"), "Add Folders Inside the Selected Node…"),
            UpdateFromFolders => named(&|title| format!("Update “{title}” From Its Folders"), "Update the Tree From Its Folders"),
            ToHistory => if self.item().is_some_and(|item| item.archived) { "Move Back From History" } else { "Move to History" }.to_string(),
            HideNode => if self.item().is_some_and(|item| item.hidden) { "Show Again" } else { "Hide" }.to_string(),
            ProjectSettings => if self.item().is_some_and(|item| item.collection) { "Project Collection Settings…" } else { "Project Settings…" }.to_string(),
            ToggleAssistant => if self.assistant_in_panel { "Hide Assistant" } else { "Show Assistant" }.to_string(),
            AssistantWindow => if self.assistant_in_window { "Put the Assistant Back in the Main Window" } else { "Open the Assistant in Its Own Window" }.to_string(),
            _ => action.title().to_string(),
        }
    }

    fn entry(&self, action: ShortcutAction) -> MenuEntry {
        let checked = match action {
            ShortcutAction::ShowHidden => self.show_hidden,
            ShortcutAction::IncludeSubnodes => self.include_subnodes,
            _ => false,
        };
        MenuEntry::Item { action, title: self.title(action), enabled: self.enabled(action), checked }
    }
}

/// The menus after the application's own, in the Swift app's order: File, View, Node, Assistant.
pub fn menus(state: &MenuState) -> Vec<Menu> {
    use ShortcutAction::*;
    let build = |items: &[Option<ShortcutAction>]| items.iter().map(|item| item.map_or(MenuEntry::Separator, |action| state.entry(action))).collect::<Vec<_>>();
    vec![
        Menu { name: "File", entries: build(&[Some(NewWindow), Some(OpenInNewWindow), None, Some(NewNode), Some(NewTopNode), None, Some(OpenTree), Some(AddTopFolders), Some(AddFoldersInside), Some(AddExistingFolders)]) },
        Menu {
            name: "View",
            entries: build(&[
                Some(ToggleSidebar), Some(Search), None, Some(ShowHidden), Some(Refresh), Some(UpdateFromFolders), None,
                Some(Notes), Some(Files), Some(Documents), Some(Meetings), Some(Emails), Some(Attachments), Some(References), Some(Workstreams), Some(Story),
                None, Some(IncludeSubnodes),
            ]),
        },
        Menu {
            name: "Node",
            entries: build(&[
                Some(PreviousNode), Some(NextNode), None, Some(Rename), Some(MoveNode), Some(MoveUp), Some(MoveDown), None, Some(ToHistory), Some(HideNode), Some(MoveToTrash), None,
                Some(ShowInFinder), Some(OpenInCmux), Some(OpenClaude), None, Some(AddEmails), Some(LinkMeeting), Some(AddReference), None, Some(ProjectSettings),
            ]),
        },
        Menu {
            name: "Assistant",
            entries: build(&[Some(ToggleAssistant), Some(AssistantWindow), None, Some(NewConversation), Some(StopAnswer), None, Some(AssistantTasks), Some(AssistantHistory), Some(AssistantActivity)]),
        },
    ]
}
