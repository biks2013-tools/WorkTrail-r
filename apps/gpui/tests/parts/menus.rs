//! The menu bar: drawn for the main window in front (titles that name its node, items disabled where they cannot be
//! used), and every operation of it done by the window, the key of a disabled one doing nothing.

use super::*;
use gpui_kit::OwnedMenuItem;
use worktrail_gpui::keys::Operate;
use worktrail_gpui::shell::DryOpen;
use worktrail_view::workspace::Open;

fn go(window: WindowHandle<Root>, shell: &Entity<Shell>, cx: &mut TestAppContext, act: impl FnOnce(&mut gpui_kit::Window, &mut gpui_kit::App)) {
    cx.update_window(window.into(), |_, window, cx| act(window, cx)).unwrap();
    for _ in 0..3 {
        cx.run_until_parked();
        settle(window, shell, cx);
        cx.update_window(window.into(), |_, window, cx| window.render_frame(cx)).unwrap();
    }
}

fn op(action: ShortcutAction) -> Box<dyn gpui_kit::Action> {
    Box::new(Operate::of(action))
}

/// The item of a menu by its title, and whether it can be used.
fn menu_item(cx: &mut TestAppContext, menu: &str, title: &str) -> Option<bool> {
    cx.update(|cx| {
        cx.get_menus()?.into_iter().find(|one| one.name.as_ref() == menu)?.items.into_iter().find_map(|item| match item {
            OwnedMenuItem::Action { name, disabled, .. } if name == title => Some(!disabled),
            _ => None,
        })
    })
}

#[gpui_kit::test]
fn the_menus_follow_the_window_in_front_and_each_operation_is_done(cx: &mut TestAppContext) {
    let bench = Bench::new("menus");
    bench.run(&["init"]);
    let top = bench.node("/", "Top", "folder");
    let first = bench.node("Top", "First", "project");
    let second = bench.node("Top", "Second", "project");
    let (window, shell) = open(&bench, cx);
    cx.update(|cx| cx.set_global(DryOpen::default()));
    settle(window, &shell, cx);
    go(window, &shell, cx, |window, _| window.activate_window());
    // Nothing chosen: the node's items are there and off.
    assert_eq!(menu_item(cx, "Node", "Rename…"), Some(false));
    assert_eq!(menu_item(cx, "File", "Open the Selected Node in a New Window"), Some(false));
    assert_eq!(menu_item(cx, "View", "Update the Tree From Its Folders"), Some(true));
    // A key of a disabled item does nothing.
    go(window, &shell, cx, |window, cx| window.dispatch_action(op(ShortcutAction::Rename), cx));
    go(window, &shell, cx, |window, _| assert!(window.try_find("form-title").is_none()));
    // A node chosen: the titles name it.
    go(window, &shell, cx, |window, cx| window.click(format!("node-{first}"), cx));
    assert_eq!(menu_item(cx, "File", "Open “First” in a New Window"), Some(true));
    assert_eq!(menu_item(cx, "View", "Update “First” From Its Folders"), Some(true));
    assert_eq!(menu_item(cx, "Node", "Move Up"), Some(false), "the first of its folder");
    assert_eq!(menu_item(cx, "Node", "Move Down"), Some(true));
    assert_eq!(menu_item(cx, "Node", "Move to History"), Some(true));
    assert_eq!(menu_item(cx, "Node", "Project Settings…"), Some(true));
    // The sections.
    let view = |cx: &mut TestAppContext| cx.update(|cx| shell.read(cx).model().view());
    for (action, tab) in [
        (ShortcutAction::Notes, DetailTab::Notes),
        (ShortcutAction::Files, DetailTab::Files),
        (ShortcutAction::Meetings, DetailTab::Meetings),
        (ShortcutAction::Emails, DetailTab::Emails),
        (ShortcutAction::Attachments, DetailTab::Attachments),
        (ShortcutAction::References, DetailTab::References),
        (ShortcutAction::Workstreams, DetailTab::Workstreams),
        (ShortcutAction::Story, DetailTab::Story),
        (ShortcutAction::Documents, DetailTab::Documents),
    ] {
        go(window, &shell, cx, |window, cx| window.dispatch_action(op(action), cx));
        assert_eq!(view(cx).tab, tab, "{action:?}");
    }
    // The node: next and previous, down and up, to History and back, hidden and shown again, its folder.
    go(window, &shell, cx, |window, cx| window.dispatch_action(op(ShortcutAction::NextNode), cx));
    assert_eq!(view(cx).selection.as_deref(), Some(second.as_str()));
    go(window, &shell, cx, |window, cx| window.dispatch_action(op(ShortcutAction::PreviousNode), cx));
    assert_eq!(view(cx).selection.as_deref(), Some(first.as_str()));
    let order = |cx: &mut TestAppContext| view(cx).roots.iter().find(|root| root.id == top).map(|root| root.children.iter().map(|child| child.id.clone()).collect::<Vec<_>>()).unwrap();
    go(window, &shell, cx, |window, cx| window.dispatch_action(op(ShortcutAction::MoveDown), cx));
    assert_eq!(order(cx), [second.clone(), first.clone()]);
    go(window, &shell, cx, |window, cx| window.dispatch_action(op(ShortcutAction::MoveUp), cx));
    assert_eq!(order(cx), [first.clone(), second.clone()]);
    // (Hidden items shown, so that the hidden node stays in the list and chosen.)
    go(window, &shell, cx, |window, cx| window.dispatch_action(op(ShortcutAction::ShowHidden), cx));
    go(window, &shell, cx, |window, cx| window.dispatch_action(op(ShortcutAction::HideNode), cx));
    assert_eq!(menu_item(cx, "Node", "Show Again"), Some(true));
    go(window, &shell, cx, |window, cx| window.dispatch_action(op(ShortcutAction::HideNode), cx));
    assert_eq!(menu_item(cx, "Node", "Hide"), Some(true));
    go(window, &shell, cx, |window, cx| window.dispatch_action(op(ShortcutAction::ToHistory), cx));
    assert_eq!(menu_item(cx, "Node", "Move Back From History"), Some(true));
    go(window, &shell, cx, |window, cx| window.dispatch_action(op(ShortcutAction::ToHistory), cx));
    go(window, &shell, cx, |window, cx| window.dispatch_action(op(ShortcutAction::ShowInFinder), cx));
    assert!(matches!(cx.update(|cx| cx.global::<DryOpen>().0.lock().unwrap().pop()), Some(Open::Finder(path)) if path.ends_with("First")));
    // The sheets of the node and of the tree.
    for (action, title) in [
        (ShortcutAction::MoveNode, "Move “First”"),
        (ShortcutAction::AddReference, "Add a reference to…"),
        (ShortcutAction::NewTopNode, "New project collection"),
        (ShortcutAction::NewNode, "New node in “First”"),
    ] {
        go(window, &shell, cx, |window, cx| window.dispatch_action(op(action), cx));
        go(window, &shell, cx, |window, cx| {
            assert_eq!(window.find("form-title").label(), Some(title), "{action:?}");
            window.press("escape", cx);
        });
    }
    // Show Hidden is checked in the menu; Refresh reads the tree again.
    let checked = cx.update(|cx| cx.get_menus().unwrap().into_iter().find(|menu| menu.name.as_ref() == "View").unwrap().items.into_iter().find_map(|item| match item {
        OwnedMenuItem::Action { name, checked, .. } if name == "Show Hidden Items" => Some(checked),
        _ => None,
    }));
    assert_eq!(checked, Some(true));
    bench.node("Top", "Third", "project");
    go(window, &shell, cx, |window, cx| window.dispatch_action(op(ShortcutAction::Refresh), cx));
    assert_eq!(order(cx).len(), 3);
    // Windows: a new one, and one on the node.
    let before = cx.update(|cx| cx.windows().len());
    go(window, &shell, cx, |window, cx| window.dispatch_action(op(ShortcutAction::OpenInNewWindow), cx));
    go(window, &shell, cx, |window, cx| window.dispatch_action(op(ShortcutAction::NewWindow), cx));
    assert_eq!(cx.update(|cx| cx.windows().len()), before + 2);
}
