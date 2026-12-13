//! What the windows know of one another: the main windows by their id, the windows that belong to one of them (Add
//! Emails, the assistant's), and where a window was left, for the next time it opens.

use gpui_kit::*;
use std::collections::HashMap;
use worktrail_view::memory::Store;
use worktrail_view::split_memory::{Rect, WindowMemory};

#[derive(Default)]
struct Windows {
    mains: HashMap<String, AnyWindowHandle>,
    owned: Vec<(String, &'static str, AnyWindowHandle)>,
}

impl Global for Windows {}

/// The names the frames are kept under.
pub const MAIN: &str = "view.window.main";
pub const ADD_EMAIL: &str = "view.window.add-email";
pub const ASSISTANT: &str = "view.window.assistant";

pub(crate) fn main_appeared(id: &str, window: AnyWindowHandle, cx: &mut App) {
    cx.default_global::<Windows>().mains.insert(id.to_string(), window);
}

/// A main window is gone: the windows that belong to it close with it.
pub(crate) fn main_gone(id: &str, cx: &mut App) {
    let windows = cx.default_global::<Windows>();
    windows.mains.remove(id);
    let its: Vec<AnyWindowHandle> = windows.owned.iter().filter(|(owner, _, _)| owner == id).map(|(_, _, window)| *window).collect();
    windows.owned.retain(|(owner, _, _)| owner != id);
    cx.defer(move |cx| {
        for window in its {
            let _ = window.update(cx, |_, window, _| window.remove_window());
        }
    });
}

pub(crate) fn owned_appeared(owner: &str, kind: &'static str, window: AnyWindowHandle, cx: &mut App) {
    let windows = cx.default_global::<Windows>();
    windows.owned.retain(|(of, what, _)| !(of == owner && *what == kind));
    windows.owned.push((owner.to_string(), kind, window));
}

pub(crate) fn owned_gone(owner: &str, kind: &'static str, cx: &mut App) {
    cx.default_global::<Windows>().owned.retain(|(of, what, _)| !(of == owner && *what == kind));
}

/// The window of a kind that belongs to a main window, when it is open.
pub fn owned(owner: &str, kind: &'static str, cx: &App) -> Option<AnyWindowHandle> {
    cx.try_global::<Windows>()?.owned.iter().find(|(of, what, _)| of == owner && *what == kind).map(|(_, _, window)| *window)
}

pub fn main(id: &str, cx: &App) -> Option<AnyWindowHandle> {
    cx.try_global::<Windows>()?.mains.get(id).copied()
}

/// The main window in front, or any of them: the one a new main window opens beside.
pub fn a_main(cx: &App) -> Option<AnyWindowHandle> {
    let windows = cx.try_global::<Windows>()?;
    cx.active_window().filter(|front| windows.mains.values().any(|main| main == front)).or_else(|| windows.mains.values().next().copied())
}

/// Something asked in a window that belongs to a main window (a menu's command, a hot key) is the main window's to
/// do: the menus act on the model of the window in front, also when that is its Add Emails or assistant window.
pub(crate) fn forward(owner: &str, action: Box<dyn Action>, cx: &mut App) {
    let Some(window) = main(owner, cx) else { return };
    cx.defer(move |cx| {
        let _ = window.update(cx, |_, window, cx| window.dispatch_action(action, cx));
    });
}

/// A frame of the screen as the kept text has it: measured from the lower left of the first display.
fn kept(bounds: Bounds<Pixels>, tall: f64) -> Rect {
    let (x, y, width, height) = (f64::from(f32::from(bounds.origin.x)), f64::from(f32::from(bounds.origin.y)), f64::from(f32::from(bounds.size.width)), f64::from(f32::from(bounds.size.height)));
    Rect::new(x, tall - y - height, width, height)
}

fn shown(frame: Rect, tall: f64) -> Bounds<Pixels> {
    let height = frame.height.abs();
    Bounds { origin: point(px(frame.x as f32), px((tall - frame.y - height) as f32)), size: size(px(frame.width.abs() as f32), px(height as f32)) }
}

fn tall(cx: &App) -> f64 {
    cx.primary_display().map_or(0., |display| f64::from(f32::from(display.bounds().size.height)))
}

/// Where a window of the name opens: beside `sibling` (another window of the kind, in front), or where it was left
/// when that is still on a screen, or in the middle with the size given.
pub fn opening(name: &str, store: &impl Store, sibling: Option<Bounds<Pixels>>, otherwise: Size<Pixels>, cx: &App) -> Bounds<Pixels> {
    let tall = tall(cx);
    let screens: Vec<Rect> = cx.displays().iter().map(|display| kept(display.bounds(), tall)).collect();
    let sibling = sibling.map(|bounds| (kept(bounds, tall), screens.first().cloned()));
    match WindowMemory::new(name).opening_frame(store, sibling, &screens) {
        Some(frame) => shown(frame, tall),
        None => Bounds::centered(None, otherwise, cx),
    }
}

/// Keeps where the window is, after it was moved or resized.
pub fn keep(name: &str, store: &impl Store, window: &Window, cx: &App) {
    // A window is opened with the size of what it shows (`WindowBounds` sets the content), and its bounds count the
    // title bar too: the size kept is the content's, the place the frame's. Kept with the title bar, the window grew
    // by it at every start.
    let frame = window.window_bounds().get_bounds();
    let content = Bounds { origin: frame.origin, size: window.viewport_size() };
    let _ = WindowMemory::new(name).keep(store, kept(content, tall(cx)), window.is_fullscreen());
}
