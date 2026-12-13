//! Port of app/Sources/worktree-app/SplitMemory.swift: only the logic that draws nothing.
//!
//! Kept: how a divider's position and whether its left pane is closed are named, read, clamped and kept
//! (`SplitPanes`), and how a window's frame is named, written, read back, checked against the screens and
//! placed beside a window of the same kind (`WindowMemory`). Left out as drawing: the SwiftUI views themselves,
//! the cursor, the drag gesture, the fold button, the `NSView` probes and their notifications, the list of
//! windows on screen, and `WindowPin` (a window's level while the app is active).

use crate::memory::{Store, StoreError, StoredValue};

/// Swift's `max(x, y)`: `y >= x ? y : x`.
fn swift_max(x: f64, y: f64) -> f64 {
    if y >= x { y } else { x }
}

/// Swift's `min(x, y)`: `y < x ? y : x`.
fn swift_min(x: f64, y: f64) -> f64 {
    if y < x { y } else { x }
}

/// Two panes side by side with a divider that is dragged, like `HSplitView`, but the width of the
/// left pane is the app's own value: it stays where it was left whatever the panes show next, and
/// it is kept in the app's preferences under `name`.
#[derive(Clone, Debug, PartialEq)]
pub struct SplitPanes {
    pub name: String,
    pub ideal: f64,
    pub min_left: f64,
    pub min_right: f64,
    /// The left pane can be closed.
    pub collapsible: bool,
}

impl SplitPanes {
    pub fn new(name: &str, ideal: f64, min_left: f64, min_right: f64, collapsible: bool) -> Self {
        SplitPanes { name: name.to_string(), ideal, min_left, min_right, collapsible }
    }

    /// Where the width of the left pane is kept: "view.<name>" (a number).
    pub fn width_key(&self) -> String {
        format!("view.{}", self.name)
    }

    /// Where the left pane being closed is kept: "view.<name>.closed" (a flag).
    pub fn closed_key(&self) -> String {
        format!("view.{}.closed", self.name)
    }

    /// The kept width, or `ideal` when none is kept.
    pub fn width(&self, store: &impl Store) -> f64 {
        store.number(&self.width_key()).unwrap_or(self.ideal)
    }

    pub fn save_width(&self, store: &impl Store, width: f64) -> Result<(), StoreError> {
        store.put(&self.width_key(), StoredValue::Number(width))
    }

    /// The left pane is closed: kept like the width (only drawn closed where `collapsible`).
    pub fn closed(&self, store: &impl Store) -> bool {
        store.flag(&self.closed_key()).unwrap_or(false)
    }

    /// Whether the panes are drawn with the left one closed.
    pub fn shows_closed(&self, store: &impl Store) -> bool {
        self.collapsible && self.closed(store)
    }

    /// Closes the left pane or opens it again; gives the new state. Both states are kept (as `@AppStorage`
    /// does: `false` is written, not removed).
    pub fn toggle_closed(&self, store: &impl Store) -> Result<bool, StoreError> {
        let closed = !self.closed(store);
        store.put(&self.closed_key(), StoredValue::Flag(closed))?;
        Ok(closed)
    }

    /// The widest the left pane may be in an area `area_width` wide. Both panes keep their least width; in a
    /// window too narrow for both, the right one gives way.
    pub fn most(&self, area_width: f64) -> f64 {
        swift_max(self.min_left, area_width - self.min_right)
    }

    /// The width the left pane is drawn with, from the kept `width`.
    pub fn shown(&self, width: f64, area_width: f64) -> f64 {
        swift_min(swift_max(width, self.min_left), self.most(area_width))
    }

    /// The width while the divider is dragged: `from` is the width when the drag began (the shown width),
    /// `translation` how far it has moved.
    pub fn dragged(&self, from: f64, translation: f64, area_width: f64) -> f64 {
        swift_min(swift_max(from + translation, self.min_left), self.most(area_width))
    }
}

/// A rectangle as AppKit's `NSRect` (origin at the lower left).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

impl Rect {
    pub fn new(x: f64, y: f64, width: f64, height: f64) -> Self {
        Rect { x, y, width, height }
    }

    pub fn min_x(&self) -> f64 {
        swift_min(self.x, self.x + self.width)
    }
    pub fn max_x(&self) -> f64 {
        swift_max(self.x, self.x + self.width)
    }
    pub fn min_y(&self) -> f64 {
        swift_min(self.y, self.y + self.height)
    }
    pub fn max_y(&self) -> f64 {
        swift_max(self.y, self.y + self.height)
    }

    /// `offsetBy(dx:dy:)`.
    pub fn offset_by(&self, dx: f64, dy: f64) -> Rect {
        Rect { x: self.x + dx, y: self.y + dy, ..*self }
    }

    /// `CGRect.intersects`: edges that only touch do not intersect.
    pub fn intersects(&self, other: &Rect) -> bool {
        !(self.max_x() <= other.min_x()
            || other.max_x() <= self.min_x()
            || self.max_y() <= other.min_y()
            || other.max_y() <= self.min_y())
            && [self, other].iter().all(|r| !(r.x.is_nan() || r.y.is_nan() || r.width.is_nan() || r.height.is_nan()))
    }

    /// `CGRect.contains(_: CGRect)`: `other` lies wholly inside, edges included.
    pub fn contains(&self, other: &Rect) -> bool {
        other.min_x() >= self.min_x()
            && other.max_x() <= self.max_x()
            && other.min_y() >= self.min_y()
            && other.max_y() <= self.max_y()
    }

    /// `NSStringFromRect`: "{{x, y}, {width, height}}", each number as C's `%.17g`.
    pub fn to_ns_string(&self) -> String {
        format!(
            "{{{{{}, {}}}, {{{}, {}}}}}",
            format_g17(self.x),
            format_g17(self.y),
            format_g17(self.width),
            format_g17(self.height)
        )
    }

    /// `NSRectFromString`: the first four numbers found in order, characters that cannot start a number
    /// skipped; reading stops at something that starts like a number and is not one, and what was not read is 0.
    pub fn from_ns_string(text: &str) -> Rect {
        let mut values = [0.0; 4];
        let mut rest = text;
        for value in values.iter_mut() {
            let Some(start) = rest.find(|c: char| c.is_ascii_digit() || matches!(c, '+' | '-' | '.')) else { break };
            rest = &rest[start..];
            let Some((number, used)) = scan_double(rest) else { break };
            *value = number;
            rest = &rest[used..];
        }
        Rect::new(values[0], values[1], values[2], values[3])
    }
}

/// A number at the start of `text` as `strtod` reads it (decimal with an exponent, or a hexadecimal integer):
/// the value and the bytes it took.
fn scan_double(text: &str) -> Option<(f64, usize)> {
    let bytes = text.as_bytes();
    let mut at = 0;
    let negative = match bytes.first() {
        Some(b'+') => {
            at = 1;
            false
        }
        Some(b'-') => {
            at = 1;
            true
        }
        _ => false,
    };
    if bytes.len() > at + 2 && bytes[at] == b'0' && matches!(bytes[at + 1], b'x' | b'X') && bytes[at + 2].is_ascii_hexdigit() {
        let digits_start = at + 2;
        let mut end = digits_start;
        let mut value = 0.0f64;
        while end < bytes.len() && bytes[end].is_ascii_hexdigit() {
            value = value * 16.0 + f64::from((bytes[end] as char).to_digit(16).unwrap_or(0));
            end += 1;
        }
        return Some((if negative { -value } else { value }, end));
    }
    let mut end = at;
    let mut digits = 0;
    while end < bytes.len() && bytes[end].is_ascii_digit() {
        end += 1;
        digits += 1;
    }
    if end < bytes.len() && bytes[end] == b'.' {
        end += 1;
        while end < bytes.len() && bytes[end].is_ascii_digit() {
            end += 1;
            digits += 1;
        }
    }
    if digits == 0 {
        return None;
    }
    if end < bytes.len() && matches!(bytes[end], b'e' | b'E') {
        let mut exponent_end = end + 1;
        if exponent_end < bytes.len() && matches!(bytes[exponent_end], b'+' | b'-') {
            exponent_end += 1;
        }
        let exponent_digits_start = exponent_end;
        while exponent_end < bytes.len() && bytes[exponent_end].is_ascii_digit() {
            exponent_end += 1;
        }
        if exponent_end > exponent_digits_start {
            end = exponent_end;
        }
    }
    let mut number = &text[..end];
    if number.starts_with('+') {
        number = &number[1..];
    }
    number.parse::<f64>().ok().map(|value| (value, end))
}

/// C's `printf("%.17g", value)`.
fn format_g17(value: f64) -> String {
    const PRECISION: i32 = 17;
    if value.is_nan() {
        return "nan".to_string();
    }
    if value.is_infinite() {
        return if value < 0.0 { "-inf" } else { "inf" }.to_string();
    }
    if value == 0.0 {
        return if value.is_sign_negative() { "-0" } else { "0" }.to_string();
    }
    let scientific = format!("{:.*e}", (PRECISION - 1) as usize, value);
    let (mantissa, exponent) = scientific.split_once('e').unwrap_or((&scientific, "0"));
    let exponent: i32 = exponent.parse().unwrap_or(0);
    if !(-4..PRECISION).contains(&exponent) {
        let mantissa = strip_zeros(mantissa);
        let sign = if exponent < 0 { '-' } else { '+' };
        format!("{mantissa}e{sign}{:02}", exponent.abs())
    } else {
        let fixed = format!("{:.*}", (PRECISION - 1 - exponent) as usize, value);
        strip_zeros(&fixed).to_string()
    }
}

fn strip_zeros(number: &str) -> &str {
    if number.contains('.') { number.trim_end_matches('0').trim_end_matches('.') } else { number }
}

/// Remembers where a window was left and how big it was, under `name` (the whole key, e.g.
/// "view.window.main"), as the text of `NSStringFromRect`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WindowMemory {
    pub name: String,
}

impl WindowMemory {
    pub fn new(name: &str) -> Self {
        WindowMemory { name: name.to_string() }
    }

    /// Where a window that opens goes. `sibling`: the frontmost other window on screen kept under the same name,
    /// with the visible frame of its screen (or of the main screen; `None` when there is no screen). Without one,
    /// the kept frame when it is still on one of `screens` (their visible frames). `None`: leave the window where
    /// the system put it.
    pub fn opening_frame(&self, store: &impl Store, sibling: Option<(Rect, Option<Rect>)>, screens: &[Rect]) -> Option<Rect> {
        match sibling {
            Some((other, screen)) => Some(Self::beside(other, screen)),
            None => self.kept_frame(store, screens),
        }
    }

    /// A second window of the kind: beside the one in front, not exactly on top of it.
    pub fn beside(other: Rect, screen: Option<Rect>) -> Rect {
        let mut frame = other.offset_by(28.0, -28.0);
        if let Some(screen) = screen
            && !screen.contains(&frame)
        {
            frame.x = screen.min_x() + 28.0;
            frame.y = screen.max_y() - frame.height.abs() - 28.0;
        }
        frame
    }

    /// The kept frame, only when it is larger than 100 × 100 and still on a screen: a display may have gone since.
    pub fn kept_frame(&self, store: &impl Store, screens: &[Rect]) -> Option<Rect> {
        let text = store.text(&self.name)?;
        let frame = Rect::from_ns_string(&text);
        // `CGRect.width` / `height` are of the standardized rectangle: never negative.
        (frame.width.abs() > 100.0 && frame.height.abs() > 100.0 && screens.iter().any(|screen| screen.intersects(&frame)))
            .then_some(frame)
    }

    /// Keeps the frame after a move or a resize; not while in full screen, whose frame is the screen's, not where
    /// the window was left. Gives whether it was kept.
    pub fn keep(&self, store: &impl Store, frame: Rect, full_screen: bool) -> Result<bool, StoreError> {
        if full_screen {
            return Ok(false);
        }
        store.put(&self.name, StoredValue::Text(frame.to_ns_string()))?;
        Ok(true)
    }
}
