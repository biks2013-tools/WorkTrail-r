//! Tests of our own: the Swift has none for SplitMemory.swift. Expected texts of `NSStringFromRect` and
//! `NSRectFromString` were printed by the Swift (swiftc 6.4.2, AppKit).

use worktrail_view::memory::{MemoryStore, Store, StoredValue};
use worktrail_view::split_memory::{Rect, SplitPanes, WindowMemory};

#[test]
fn a_dividers_place_is_named_kept_and_clamped() {
    let store = MemoryStore::new();
    let split = SplitPanes::new("split.files", 520.0, 300.0, 300.0, true);
    assert_eq!(split.width_key(), "view.split.files");
    assert_eq!(split.closed_key(), "view.split.files.closed");
    assert_eq!(split.width(&store), 520.0);
    split.save_width(&store, 410.0).unwrap();
    assert_eq!(split.width(&store), 410.0);
    assert_eq!(store.get("view.split.files"), Some(StoredValue::Number(410.0)));

    // A window wide enough for both.
    assert_eq!(split.most(1000.0), 700.0);
    assert_eq!(split.shown(410.0, 1000.0), 410.0);
    assert_eq!(split.shown(100.0, 1000.0), 300.0);
    assert_eq!(split.shown(900.0, 1000.0), 700.0);
    // Too narrow for both: the right one gives way.
    assert_eq!(split.most(500.0), 300.0);
    assert_eq!(split.shown(410.0, 500.0), 300.0);
    // A drag from the shown width.
    assert_eq!(split.dragged(410.0, 50.0, 1000.0), 460.0);
    assert_eq!(split.dragged(410.0, -500.0, 1000.0), 300.0);
    assert_eq!(split.dragged(410.0, 500.0, 1000.0), 700.0);
}

#[test]
fn the_left_pane_is_closed_and_opened_again_and_both_are_kept() {
    let store = MemoryStore::new();
    let split = SplitPanes::new("split.emails", 340.0, 240.0, 360.0, true);
    assert!(!split.closed(&store));
    assert!(split.toggle_closed(&store).unwrap());
    assert!(split.shows_closed(&store));
    assert!(!split.toggle_closed(&store).unwrap());
    assert_eq!(store.get("view.split.emails.closed"), Some(StoredValue::Flag(false)));
    // Not collapsible: never drawn closed, whatever is kept.
    let fixed = SplitPanes::new("split.emails", 340.0, 240.0, 360.0, false);
    store.put("view.split.emails.closed", StoredValue::Flag(true)).unwrap();
    assert!(fixed.closed(&store) && !fixed.shows_closed(&store));
}

#[test]
fn a_frame_is_written_and_read_as_appkit_does() {
    assert_eq!(Rect::new(10.5, -20.0, 800.0, 600.25).to_ns_string(), "{{10.5, -20}, {800, 600.25}}");
    assert_eq!(
        Rect::new(0.1, 1e-7, 1234567.891, 1e20).to_ns_string(),
        "{{0.10000000000000001, 9.9999999999999995e-08}, {1234567.8910000001, 1e+20}}"
    );
    let numbers = [
        (0.0, "0"),
        (-0.0, "-0"),
        (1e16, "10000000000000000"),
        (1e17, "1e+17"),
        (123456789012345678.0, "1.2345678901234568e+17"),
        (1e-5, "1.0000000000000001e-05"),
        (0.0001, "0.0001"),
        (100.0, "100"),
        (-28.0, "-28"),
        (1e-300, "1e-300"),
        (12345678901234567.0, "12345678901234568"),
        (f64::NAN, "nan"),
        (f64::INFINITY, "inf"),
    ];
    for (value, text) in numbers {
        assert_eq!(Rect::new(value, 0.0, 0.0, 0.0).to_ns_string(), format!("{{{{{text}, 0}}, {{0, 0}}}}"));
    }
    let read = [
        ("{{1, 2}, {3, 4}}", (1.0, 2.0, 3.0, 4.0)),
        ("garbage", (0.0, 0.0, 0.0, 0.0)),
        ("{{1.5,2},{3", (1.5, 2.0, 3.0, 0.0)),
        ("1 2 3 4", (1.0, 2.0, 3.0, 4.0)),
        ("{{-1e2, 2}, {3, 4}}", (-100.0, 2.0, 3.0, 4.0)),
        ("a1 b2 c3 d4", (1.0, 2.0, 3.0, 4.0)),
        ("{{1, x}, {3, 4}}", (1.0, 3.0, 4.0, 0.0)),
        ("{{.5, -.5}, {+3, 4}}", (0.5, -0.5, 3.0, 4.0)),
        ("{{1-2}, {3,4}}", (1.0, -2.0, 3.0, 4.0)),
        ("{{1.5e, 2}, {3, 4}}", (1.5, 2.0, 3.0, 4.0)),
        ("x-y 7", (0.0, 0.0, 0.0, 0.0)),
        ("{{0x10, 2}, {3, 4}}", (16.0, 2.0, 3.0, 4.0)),
        ("1 -x 3 4", (1.0, 0.0, 0.0, 0.0)),
        ("1 . 3 4", (1.0, 0.0, 0.0, 0.0)),
        ("{{1, 2}, {3e2, 4E-1}}", (1.0, 2.0, 300.0, 0.4)),
        ("1e 2", (1.0, 2.0, 0.0, 0.0)),
        ("{{inf, nan}, {3, 4}}", (3.0, 4.0, 0.0, 0.0)),
        ("e5 1 2 3 4", (5.0, 1.0, 2.0, 3.0)),
    ];
    for (text, (x, y, w, h)) in read {
        assert_eq!(Rect::from_ns_string(text), Rect::new(x, y, w, h), "{text}");
    }
}

#[test]
fn rectangles_meet_and_hold_as_core_graphics_says() {
    let a = Rect::new(0.0, 0.0, 100.0, 100.0);
    assert!(!a.intersects(&Rect::new(100.0, 0.0, 50.0, 50.0)));
    assert!(a.contains(&Rect::new(0.0, 0.0, 100.0, 100.0)));
    assert!(a.contains(&Rect::new(10.0, 10.0, 0.0, 0.0)));
    assert!(a.intersects(&Rect::new(10.0, 10.0, 0.0, 0.0)));
}

#[test]
fn a_window_opens_where_it_was_left_while_that_is_on_a_screen() {
    let store = MemoryStore::new();
    let main = WindowMemory::new("view.window.main");
    let screen = Rect::new(0.0, 0.0, 1512.0, 945.0);
    assert_eq!(main.opening_frame(&store, None, &[screen]), None);

    let frame = Rect::new(120.0, 80.0, 1100.0, 700.0);
    assert!(main.keep(&store, frame, false).unwrap());
    assert_eq!(store.text("view.window.main").as_deref(), Some("{{120, 80}, {1100, 700}}"));
    assert_eq!(main.opening_frame(&store, None, &[screen]), Some(frame));
    // In full screen nothing is kept.
    assert!(!main.keep(&store, screen, true).unwrap());
    assert_eq!(main.kept_frame(&store, &[screen]), Some(frame));
    // A display that has gone, or a frame too small, is not used.
    assert_eq!(main.kept_frame(&store, &[Rect::new(3000.0, 0.0, 1920.0, 1080.0)]), None);
    store.put("view.window.main", StoredValue::Text("{{0, 0}, {100, 700}}".into())).unwrap();
    assert_eq!(main.kept_frame(&store, &[screen]), None);
    // Sizes are of the standardized rectangle, as CGRect's `width` (the Swift prints 500 for this one).
    store.put("view.window.main", StoredValue::Text("{{900, 900}, {-500, -500}}".into())).unwrap();
    assert_eq!(main.kept_frame(&store, &[screen]), Some(Rect::new(900.0, 900.0, -500.0, -500.0)));
}

#[test]
fn a_second_window_of_the_kind_goes_beside_the_first() {
    let store = MemoryStore::new();
    let main = WindowMemory::new("view.window.main");
    let screen = Rect::new(0.0, 0.0, 1512.0, 945.0);
    let front = Rect::new(100.0, 100.0, 800.0, 600.0);
    assert_eq!(main.opening_frame(&store, Some((front, Some(screen))), &[screen]), Some(Rect::new(128.0, 72.0, 800.0, 600.0)));
    // Off the screen: to its top left corner.
    let low = Rect::new(100.0, 10.0, 800.0, 600.0);
    assert_eq!(WindowMemory::beside(low, Some(screen)), Rect::new(28.0, 945.0 - 600.0 - 28.0, 800.0, 600.0));
    // No screen known: only moved.
    assert_eq!(WindowMemory::beside(low, None), Rect::new(128.0, -18.0, 800.0, 600.0));
}
