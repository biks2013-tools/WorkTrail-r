//! Carried from app/Tests/WorktreeKitTests/WorktreeKitTests.swift (`ShortcutTests`), with tests of our own.

use std::collections::BTreeMap;

use worktrail_view::shortcuts::Modifier::{Cmd, Control, Option as Opt, Shift};
use worktrail_view::shortcuts::{FixedShortcut, KeyShortcut, Modifier, ShortcutAction, ShortcutError, ShortcutGroup, ShortcutMap};

fn k(key: &str, modifiers: &[Modifier]) -> KeyShortcut {
    KeyShortcut::new(key, modifiers.iter().copied())
}

#[test]
fn a_key_is_read_and_written_both_ways() {
    let key = KeyShortcut::parse("cmd+shift+r").unwrap();
    assert_eq!(key, k("R", &[Shift, Cmd]));
    assert_eq!(key.text(), "shift+cmd+r");
    assert_eq!(key.display(), "⇧⌘R");
    assert_eq!(KeyShortcut::parse("⌥⌘down").unwrap(), k("down", &[Opt, Cmd]));
    assert_eq!(KeyShortcut::parse(&key.text()).unwrap(), key);
    assert_eq!(k("delete", &[Cmd]).display(), "⌘⌫");
    assert_eq!(KeyShortcut::parse("cmd+nothing"), Err(ShortcutError::Invalid("cmd+nothing".into())));
    assert_eq!(KeyShortcut::parse("hyper+r"), Err(ShortcutError::Invalid("hyper+r".into())));
}

#[test]
fn the_defaults_do_not_clash_with_each_other_or_with_the_fixed_keys() {
    let map = ShortcutMap::default();
    for action in ShortcutAction::ALL {
        let Some(key) = action.default_shortcut() else { continue };
        assert_eq!(map.conflicts(action, &key), Vec::<String>::new(), "{} {}", action.title(), key.display());
        assert!(key.modifiers().contains(&Cmd) || key.modifiers().contains(&Control));
    }
    // Every section of a node has its operation, by the same name.
    for name in ["notes", "files", "documents", "meetings", "emails", "attachments", "references", "workstreams", "story"] {
        assert_eq!(ShortcutAction::from_raw_value(name).map(|a| a.group()), Some(ShortcutGroup::Sections));
    }
}

#[test]
fn a_key_of_the_users_is_checked_kept_and_taken_back() {
    let mut map = ShortcutMap::default();
    // Taken by another operation, by the system, or without ⌘ / ⌃: refused, nothing changes.
    assert_eq!(
        map.set(ShortcutAction::Refresh, Some(k("n", &[Cmd]))),
        Err(ShortcutError::Conflict("⌘N".into(), vec!["New Node…".into()]))
    );
    assert_eq!(
        map.set(ShortcutAction::Refresh, Some(k("q", &[Cmd]))),
        Err(ShortcutError::Conflict("⌘Q".into(), vec!["Quit (system)".into()]))
    );
    assert_eq!(
        map.set(ShortcutAction::Refresh, Some(k(",", &[Cmd]))),
        Err(ShortcutError::Conflict("⌘,".into(), vec!["Settings (system)".into()]))
    );
    assert_eq!(map.set(ShortcutAction::Refresh, Some(k("r", &[Shift]))), Err(ShortcutError::NeedsModifier("⇧R".into())));
    assert!(map.custom().is_empty());

    map.set(ShortcutAction::Refresh, Some(k("u", &[Cmd]))).unwrap();
    assert_eq!(map.shortcut(ShortcutAction::Refresh), Some(k("u", &[Cmd])));
    assert_eq!(map.custom(), &BTreeMap::from([("refresh".to_string(), "cmd+u".to_string())]));
    assert!(map.is_customized(ShortcutAction::Refresh));
    // An operation without a default gets one; one with a default can be left without.
    assert_eq!(map.shortcut(ShortcutAction::LinkMeeting), None);
    map.set(ShortcutAction::LinkMeeting, Some(k("r", &[Cmd]))).unwrap();
    map.set(ShortcutAction::NewNode, None).unwrap();
    assert_eq!(map.shortcut(ShortcutAction::NewNode), None);
    assert_eq!(map.display(ShortcutAction::NewNode), "");
    assert_eq!(map.custom().get("newNode").map(String::as_str), Some("none"));
    // What is kept is read again as it was.
    assert_eq!(ShortcutMap::new(map.custom().clone()), map);

    // Refresh cannot go back to ⌘R while Link Meeting has it.
    assert!(map.reset(Some(&[ShortcutAction::Refresh])).is_err());
    assert_eq!(map.shortcut(ShortcutAction::Refresh), Some(k("u", &[Cmd])));
    // The default given again is not kept as a change.
    map.set(ShortcutAction::NewNode, Some(k("n", &[Cmd]))).unwrap();
    assert_eq!(map.custom().get("newNode"), None);
    map.reset(None).unwrap();
    assert!(map.custom().is_empty());
    assert_eq!(map.shortcut(ShortcutAction::Refresh), Some(k("r", &[Cmd])));
}

// Tests of our own.

#[test]
fn the_table_of_operations_is_complete_and_as_in_swift() {
    assert_eq!(ShortcutAction::ALL.len(), 47);
    let count = |group| ShortcutAction::ALL.iter().filter(|a| a.group() == group).count();
    assert_eq!(
        [ShortcutGroup::Windows, ShortcutGroup::Tree, ShortcutGroup::Node, ShortcutGroup::Sections, ShortcutGroup::Assistant]
            .map(count),
        [6, 9, 16, 9, 7]
    );
    assert_eq!(ShortcutAction::ALL.iter().filter(|a| a.default_shortcut().is_none()).count(), 2);
    for action in ShortcutAction::ALL {
        assert_eq!(ShortcutAction::from_raw_value(action.raw_value()), Some(action));
        assert_eq!(action.id(), action.raw_value());
    }
    let check = |action: ShortcutAction, raw: &str, title: &str, group: ShortcutGroup, display: Option<&str>| {
        assert_eq!(action.raw_value(), raw);
        assert_eq!(action.title(), title);
        assert_eq!(action.group(), group);
        assert_eq!(action.default_shortcut().map(|s| s.display()).as_deref(), display);
    };
    check(ShortcutAction::NewWindow, "newWindow", "New Window", ShortcutGroup::Windows, Some("⌥⌘N"));
    check(ShortcutAction::ShowHidden, "showHidden", "Show Hidden Items", ShortcutGroup::Windows, Some("⇧⌘."));
    check(ShortcutAction::OpenTree, "openTree", "Open Tree Folder…", ShortcutGroup::Tree, Some("⌥⇧⌘O"));
    check(ShortcutAction::AddFoldersInside, "addFoldersInside", "Add Folders Inside the Selected Node…", ShortcutGroup::Tree, Some("⌃⌘O"));
    check(ShortcutAction::PreviousNode, "previousNode", "Previous Node", ShortcutGroup::Tree, Some("⌘["));
    check(ShortcutAction::MoveUp, "moveUp", "Move Up", ShortcutGroup::Node, Some("⌃⌘↑"));
    check(ShortcutAction::MoveToTrash, "moveToTrash", "Move to Trash…", ShortcutGroup::Node, Some("⌘⌫"));
    check(ShortcutAction::AddNote, "addNote", "Add Note (while writing one)", ShortcutGroup::Node, Some("⌘↩"));
    check(ShortcutAction::ProjectSettings, "projectSettings", "Project Settings…", ShortcutGroup::Node, Some("⇧⌘,"));
    check(ShortcutAction::LinkMeeting, "linkMeeting", "Link Meeting…", ShortcutGroup::Node, None);
    check(ShortcutAction::AddReference, "addReference", "Add Reference…", ShortcutGroup::Node, None);
    check(ShortcutAction::Story, "story", "Project Narrative", ShortcutGroup::Sections, Some("⌘9"));
    check(ShortcutAction::StopAnswer, "stopAnswer", "Stop the Answer", ShortcutGroup::Assistant, Some("⌘."));
    check(ShortcutAction::AssistantActivity, "assistantActivity", "Activity / Conversation", ShortcutGroup::Assistant, Some("⇧⌘L"));
    assert_eq!(ShortcutAction::OpenTree.default_shortcut().unwrap().text(), "option+shift+cmd+o");
    assert_eq!(ShortcutGroup::Tree.title(), "Project Explorer");
    assert_eq!(ShortcutGroup::from_raw_value("sections"), Some(ShortcutGroup::Sections));
    assert_eq!(ShortcutMap::PREFERENCES_KEY, "shortcuts.custom");
}

#[test]
fn the_fixed_keys_are_as_in_swift() {
    let all = FixedShortcut::all();
    assert_eq!(all.len(), 14);
    assert_eq!(all[0].title, "Settings (system)");
    assert_eq!(all[0].shortcut, k(",", &[Cmd]));
    assert_eq!(all[6].shortcut.display(), "⌘⇥");
    assert_eq!(all[13].title, "Redo (system)");
    assert_eq!(all[13].id(), "Redo (system)shift+cmd+z");
}

#[test]
fn a_key_the_system_has_cannot_be_given_to_any_operation() {
    let mut map = ShortcutMap::default();
    for fixed in FixedShortcut::all() {
        for action in [ShortcutAction::LinkMeeting, ShortcutAction::Refresh] {
            assert_eq!(
                map.set(action, Some(fixed.shortcut.clone())),
                Err(ShortcutError::Conflict(fixed.shortcut.display(), vec![fixed.title.clone()]))
            );
        }
    }
    assert!(map.custom().is_empty());
}

#[test]
fn two_operations_with_the_same_key_are_both_named() {
    // Kept values from elsewhere may give two operations one key: both are reported as holding it.
    let map = ShortcutMap::new(BTreeMap::from([
        ("linkMeeting".to_string(), "cmd+u".to_string()),
        ("addReference".to_string(), "cmd+u".to_string()),
    ]));
    assert_eq!(map.conflicts(ShortcutAction::Refresh, &k("u", &[Cmd])), vec!["Link Meeting…", "Add Reference…"]);
    assert_eq!(map.conflicts(ShortcutAction::LinkMeeting, &k("u", &[Cmd])), vec!["Add Reference…"]);
    // A kept value that no longer reads is no key; "none" is no key.
    let map = ShortcutMap::new(BTreeMap::from([("refresh".to_string(), "cmd+nothing".to_string())]));
    assert_eq!(map.shortcut(ShortcutAction::Refresh), None);
    assert!(map.is_customized(ShortcutAction::Refresh));
}

#[test]
fn reset_of_some_operations_and_its_refusal() {
    let mut map = ShortcutMap::default();
    map.set(ShortcutAction::Refresh, Some(k("u", &[Cmd]))).unwrap();
    map.set(ShortcutAction::LinkMeeting, Some(k("r", &[Cmd]))).unwrap();
    let before = map.clone();
    assert_eq!(
        map.reset(Some(&[ShortcutAction::Refresh])),
        Err(ShortcutError::Conflict("⌘R (the default of Refresh)".into(), vec!["Link Meeting…".into()]))
    );
    assert_eq!(map, before);
    // Both together: Link Meeting goes back to none, so Refresh may have ⌘R again.
    map.reset(Some(&[ShortcutAction::Refresh, ShortcutAction::LinkMeeting])).unwrap();
    assert!(map.custom().is_empty());
    // Taking away a key with no default is no change either.
    map.set(ShortcutAction::LinkMeeting, None).unwrap();
    assert!(map.custom().is_empty());
}

#[test]
fn keys_read_as_the_swift_reads_them() {
    // Expected values printed by the Swift `KeyShortcut(parsing:)` (swiftc 6.4.2).
    type Expected<'a> = Option<(&'a str, &'a str, &'a str)>;
    let cases: [(&str, Expected); 19] = [
        ("\u{200B}cmd+r", Some(("r", "cmd+r", "⌘R"))),
        ("cmd++", Some(("+", "cmd++", "⌘+"))),
        ("+", Some(("+", "+", "+"))),
        ("⇧⌘R", Some(("r", "shift+cmd+r", "⇧⌘R"))),
        (" ⌘ r ", Some(("r", "cmd+r", "⌘R"))),
        ("cmd + r", Some(("r", "cmd+r", "⌘R"))),
        ("cmd+Space", Some(("space", "cmd+space", "⌘Space"))),
        ("ctrl+alt+opt+command+UP", Some(("up", "control+option+cmd+up", "⌃⌥⌘↑"))),
        ("cmd+", None),
        ("⌘", None),
        ("⌘+r", None),
        ("cmd+⌫", Some(("⌫", "cmd+⌫", "⌘⌫"))),
        ("cmd+ß", Some(("ß", "cmd+ß", "⌘SS"))),
        ("cmd+É", Some(("é", "cmd+é", "⌘É"))),
        ("⌘↩", Some(("↩", "cmd+↩", "⌘↩"))),
        ("cmd+e\u{301}", Some(("e\u{301}", "cmd+e\u{301}", "⌘E\u{301}"))),
        ("cmd+pageup", Some(("pageUp", "cmd+pageUp", "⌘⇞"))),
        ("cmd+ab", None),
        ("\u{00A0}cmd+r\u{00A0}", Some(("r", "cmd+r", "⌘R"))),
    ];
    for (input, expected) in cases {
        match expected {
            Some((key, text, display)) => {
                let parsed = KeyShortcut::parse(input).unwrap_or_else(|e| panic!("{input}: {e}"));
                assert_eq!((parsed.key(), parsed.text().as_str(), parsed.display().as_str()), (key, text, display), "{input}");
            }
            None => assert_eq!(KeyShortcut::parse(input), Err(ShortcutError::Invalid(input.to_string())), "{input}"),
        }
    }
    assert_eq!("cmd+u".parse::<KeyShortcut>().unwrap(), k("u", &[Cmd]));
}

#[test]
fn errors_say_what_the_swift_says() {
    assert_eq!(
        ShortcutError::Invalid("x".into()).to_string(),
        "\"x\" is not a hot key. Write it as modifiers and a key, e.g. cmd+shift+r or ⇧⌘R."
    );
    assert_eq!(
        ShortcutError::NeedsModifier("⇧R".into()).to_string(),
        "⇧R has no ⌘ or ⌃: a hot key needs one, or it would fire while you type."
    );
    assert_eq!(
        ShortcutError::Conflict("⌘N".into(), vec!["A".into(), "B".into()]).to_string(),
        "⌘N is already used by A, B. Choose another, or change that one first."
    );
}
