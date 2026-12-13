//! The hot keys: every operation of `ShortcutAction` with the key the user gave it or its default, bound in the
//! main windows, shown in the menus, and changed on the Hot Keys page of Settings. Only the changes are kept, in
//! the application's preferences (`shortcuts.custom`), never in the tree or the tool's `.env`.

use gpui_kit::*;
use gpui_kit::OsAction;
use std::sync::Arc;
use worktrail_view::memory::{Store, StoredValue};
use worktrail_view::shortcuts::{KeyShortcut, Modifier, ShortcutAction, ShortcutError, ShortcutMap};

actions!(worktrail, [OpenSettings]);

/// An operation asked for by its key or its menu item: the operation by its name (`ShortcutAction::raw_value`).
#[derive(Clone, PartialEq, Debug, Action)]
#[action(namespace = worktrail, no_json)]
pub struct Operate {
    pub id: SharedString,
}

impl Operate {
    pub fn of(action: ShortcutAction) -> Operate {
        Operate { id: action.raw_value().into() }
    }

    pub fn action(&self) -> Option<ShortcutAction> {
        ShortcutAction::from_raw_value(&self.id)
    }
}

/// The names the two sides give the keys that have one: (the hot keys' name, the window system's).
const NAMES: [(&str, &str); 14] = [("return", "enter"), ("delete", "backspace"), ("deleteForward", "delete"), ("escape", "escape"), ("tab", "tab"), ("space", "space"), ("up", "up"), ("down", "down"), ("left", "left"), ("right", "right"), ("home", "home"), ("end", "end"), ("pageUp", "pageup"), ("pageDown", "pagedown")];

/// A hot key as the window system writes a key: "cmd-shift-r".
pub fn stroke(shortcut: &KeyShortcut) -> String {
    let mut parts: Vec<String> = shortcut
        .modifiers()
        .iter()
        .map(|modifier| match modifier {
            Modifier::Control => "ctrl",
            Modifier::Option => "alt",
            Modifier::Shift => "shift",
            Modifier::Cmd => "cmd",
        })
        .map(str::to_string)
        .collect();
    parts.push(NAMES.iter().find(|(name, _)| *name == shortcut.key()).map_or_else(|| shortcut.key().to_lowercase(), |(_, theirs)| theirs.to_string()));
    parts.join("-")
}

/// The hot key a pressed key is; none for a modifier alone or a key the hot keys have no name for.
pub fn shortcut_of(pressed: &Keystroke) -> Option<KeyShortcut> {
    let key = pressed.key.as_str();
    let named = NAMES.iter().find(|(_, theirs)| *theirs == key).map(|(name, _)| *name);
    if named.is_none() && key.chars().count() != 1 {
        return None;
    }
    let mut modifiers = Vec::new();
    for (held, modifier) in [(pressed.modifiers.control, Modifier::Control), (pressed.modifiers.alt, Modifier::Option), (pressed.modifiers.shift, Modifier::Shift), (pressed.modifiers.platform, Modifier::Cmd)] {
        if held {
            modifiers.push(modifier);
        }
    }
    Some(KeyShortcut::new(named.unwrap_or(key), modifiers))
}

/// The hot keys in effect, for the whole application.
pub struct Keys {
    pub map: ShortcutMap,
    pub(crate) store: Arc<dyn Store>,
}

impl Global for Keys {}

impl Keys {
    /// The application's preferences: where the hot keys and what the windows remember are kept.
    pub fn store(&self) -> Arc<dyn Store> {
        self.store.clone()
    }
}

/// The key context the operations are bound in: the main window's.
const CONTEXT: &str = "Shell";

/// A key bound to an operation (or to nothing) in the main window. None when the window system cannot read the key.
fn binding(keys: &str, action: Box<dyn Action>, cx: &App) -> Option<KeyBinding> {
    let context = KeyBindingContextPredicate::parse(CONTEXT).ok().map(std::rc::Rc::new);
    KeyBinding::load(keys, action, context, false, None, cx).ok()
}

/// Reads the user's changes and binds every operation's key. Once, when the application starts.
pub fn init(store: Arc<dyn Store>, cx: &mut App) {
    let custom = match store.get(ShortcutMap::PREFERENCES_KEY) {
        Some(StoredValue::Map(custom)) => custom,
        _ => Default::default(),
    };
    let map = ShortcutMap::new(custom);
    let bindings: Vec<KeyBinding> = ShortcutAction::ALL.into_iter().filter_map(|action| map.shortcut(action).and_then(|shortcut| binding(&stroke(&shortcut), Box::new(Operate::of(action)), cx))).collect();
    cx.bind_keys(bindings);
    cx.bind_keys([KeyBinding::new("cmd-,", OpenSettings, None)]);
    cx.set_global(Keys { map, store });
    set_menus(cx);
}

/// Puts `changed` in effect: binds what is new, takes away what no longer holds, keeps the changes, redraws the
/// menus. What could not be kept is returned, and then nothing changed.
pub fn apply(changed: ShortcutMap, cx: &mut App) -> Result<(), String> {
    let keys = cx.global::<Keys>();
    let before = keys.map.clone();
    let kept = if changed.custom().is_empty() { keys.store.remove(ShortcutMap::PREFERENCES_KEY) } else { keys.store.put(ShortcutMap::PREFERENCES_KEY, StoredValue::Map(changed.custom().clone())) };
    kept.map_err(|error| error.to_string())?;
    let (mut taken, mut given) = (Vec::new(), Vec::new());
    for action in ShortcutAction::ALL {
        let (old, new) = (before.shortcut(action), changed.shortcut(action));
        if old == new {
            continue;
        }
        // A binding cannot be taken back; the same key bound to nothing, later, takes its place.
        if let Some(old) = old {
            taken.extend(binding(&stroke(&old), Box::new(NoAction), cx));
        }
        if let Some(new) = new {
            given.extend(binding(&stroke(&new), Box::new(Operate::of(action)), cx));
        }
    }
    // The keys given come after the keys taken away, so a key that moved from one operation to another holds.
    taken.extend(given);
    cx.bind_keys(taken);
    cx.global_mut::<Keys>().map = changed;
    set_menus(cx);
    cx.refresh_windows();
    Ok(())
}

/// Gives an operation a key (none: takes its key away), if the hot keys allow it.
pub fn set(action: ShortcutAction, shortcut: Option<KeyShortcut>, cx: &mut App) -> Result<(), String> {
    let mut changed = cx.global::<Keys>().map.clone();
    changed.set(action, shortcut).map_err(|error: ShortcutError| error.to_string())?;
    apply(changed, cx)
}

/// Back to the defaults: one operation, or all.
pub fn reset(action: Option<ShortcutAction>, cx: &mut App) -> Result<(), String> {
    let mut changed = cx.global::<Keys>().map.clone();
    let one = action.map(|action| [action]);
    changed.reset(one.as_ref().map(|one| one.as_slice())).map_err(|error| error.to_string())?;
    apply(changed, cx)
}

/// What the menus were last drawn for: the state of the main window in front.
#[derive(Default)]
pub struct MenusDrawn(pub Option<worktrail_view::menus::MenuState>);

impl Global for MenusDrawn {}

/// The application's menus: its own, Edit, then File, View, Node and Assistant as the Swift app has them, for the
/// main window in front (`worktrail_view::menus`): titles that name the selected node, items disabled where they
/// cannot be used. The keys beside the items are the ones bound.
pub fn set_menus(cx: &mut App) {
    let state = cx.try_global::<MenusDrawn>().and_then(|drawn| drawn.0.clone()).unwrap_or_default();
    let mut menus = vec![Menu { name: "WorkTrail".into(), disabled: false, items: vec![MenuItem::action("Settings…", OpenSettings), MenuItem::separator(), MenuItem::action("Quit WorkTrail", crate::shell::Quit)] }];
    // Copy and Paste of the Files and Documents lists (full paths; files from the clipboard); in a text field the
    // keys are the field's own.
    menus.push(Menu { name: "Edit".into(), disabled: false, items: vec![MenuItem::os_action("Copy", crate::lists::ListCopy, OsAction::Copy), MenuItem::os_action("Paste", crate::lists::ListPaste, OsAction::Paste)] });
    for menu in worktrail_view::menus::menus(&state) {
        let items = menu
            .entries
            .into_iter()
            .map(|entry| match entry {
                worktrail_view::menus::MenuEntry::Separator => MenuItem::separator(),
                worktrail_view::menus::MenuEntry::Item { action, title, enabled, checked } => MenuItem::action(title, Operate::of(action)).disabled(!enabled).checked(checked),
            })
            .collect();
        menus.push(Menu { name: menu.name.into(), disabled: false, items });
    }
    cx.set_menus(menus);
}

/// The menus for the main window in front, drawn again only when what they show changed.
pub fn menus_for(state: worktrail_view::menus::MenuState, cx: &mut App) {
    if cx.try_global::<MenusDrawn>().is_some_and(|drawn| drawn.0.as_ref() == Some(&state)) {
        return;
    }
    cx.set_global(MenusDrawn(Some(state)));
    set_menus(cx);
}
