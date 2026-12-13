use worktrail_view::menus::{AssistantState, MenuEntry, MenuState, SelectedNode, menus};
use worktrail_view::shortcuts::ShortcutAction;

fn item<'a>(state: &MenuState, action: ShortcutAction) -> (String, bool, bool) {
    menus(state)
        .into_iter()
        .flat_map(|menu| menu.entries)
        .find_map(|entry| match entry {
            MenuEntry::Item { action: found, title, enabled, checked } if found == action => Some((title, enabled, checked)),
            _ => None,
        })
        .expect("every operation but Add Note has an item")
}

#[test]
fn every_operation_but_add_note_has_one_item_in_the_menus() {
    let all: Vec<ShortcutAction> = menus(&MenuState::default()).into_iter().flat_map(|menu| menu.entries).filter_map(|entry| match entry {
        MenuEntry::Item { action, .. } => Some(action),
        MenuEntry::Separator => None,
    }).collect();
    for action in ShortcutAction::ALL {
        let n = all.iter().filter(|one| **one == action).count();
        assert_eq!(n, usize::from(action != ShortcutAction::AddNote), "{action:?}");
    }
    assert_eq!(menus(&MenuState::default()).iter().map(|menu| menu.name).collect::<Vec<_>>(), ["File", "View", "Node", "Assistant"]);
}

#[test]
fn items_follow_the_selected_node_and_are_disabled_as_in_swift() {
    use ShortcutAction::*;
    let mut state = MenuState::default();
    // Nothing chosen: the node's items are off, the window's are on.
    assert!(!item(&state, Rename).1 && !item(&state, Documents).1 && item(&state, NewWindow).1);
    assert_eq!(item(&state, OpenInNewWindow).0, "Open the Selected Node in a New Window");
    assert_eq!(item(&state, UpdateFromFolders).0, "Update the Tree From Its Folders");
    state.selected = Some(SelectedNode { title: "Έργο".into(), external: true, archived: true, hidden: true, collection: true, can_move_up: false, can_move_down: true });
    assert_eq!(item(&state, OpenInNewWindow).0, "Open “Έργο” in a New Window");
    assert_eq!(item(&state, ToHistory).0, "Move Back From History");
    assert_eq!(item(&state, HideNode).0, "Show Again");
    assert_eq!(item(&state, ProjectSettings).0, "Project Collection Settings…");
    // A collection outside the tree is not moved or trashed; Move Up only where there is room.
    assert!(!item(&state, MoveNode).1 && !item(&state, MoveToTrash).1 && !item(&state, MoveUp).1 && item(&state, MoveDown).1);
    // Search results in the node's place: the sections are off.
    state.searching = true;
    assert!(!item(&state, Files).1 && item(&state, Rename).1);
    // No tree yet: nothing of a node.
    state.unready = true;
    assert!(!item(&state, Rename).1 && !item(&state, NewNode).1 && item(&state, OpenInNewWindow).1);
    // The assistant's items follow it.
    let mut state = MenuState { show_hidden: true, ..MenuState::default() };
    assert!(item(&state, ShowHidden).2);
    assert!(!item(&state, NewConversation).1 && !item(&state, StopAnswer).1 && !item(&state, AssistantTasks).1);
    state.assistant = Some(AssistantState { ready: true, running: true });
    state.assistant_in_panel = true;
    assert!(!item(&state, NewConversation).1 && item(&state, StopAnswer).1 && item(&state, AssistantHistory).1);
    assert_eq!(item(&state, ToggleAssistant).0, "Hide Assistant");
    assert!(state.enabled(StopAnswer) && !state.enabled(Rename));
}
