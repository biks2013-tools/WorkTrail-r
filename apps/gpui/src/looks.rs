//! The application's type, as the Swift app's: the system font at macOS's sizes. The base is 13 points (SwiftUI's
//! `.body`), and the kit's sizes follow it, since they are counted from the base (rems): `text_xs` ≈ 10 (`.caption`),
//! `text_sm` ≈ 11.4 (`.subheadline`, `.callout`), `text_lg` ≈ 14.6 (`.title3`), `text_xl` ≈ 16.3 (`.title2`). Code
//! is Menlo at 12 (`.callout` monospaced).

use gpui_kit::component::theme::Theme;
use gpui_kit::*;

/// SwiftUI's `.body` on macOS.
pub const BODY: f32 = 13.;
/// SwiftUI's `.callout`, monospaced.
pub const MONO: f32 = 12.;

/// Sets the sizes now and again whenever the theme is made anew (a change of the system's appearance sets the kit's
/// own sizes back).
pub fn init(cx: &mut App) {
    apply(cx);
    cx.observe_global::<Theme>(apply).detach();
}

fn apply(cx: &mut App) {
    let theme = Theme::global(cx);
    if theme.font_size == px(BODY) && theme.mono_font_size == px(MONO) && theme.font_family.as_ref() == ".SystemUIFont" {
        return;
    }
    let theme = Theme::global_mut(cx);
    theme.font_size = px(BODY);
    theme.mono_font_size = px(MONO);
    theme.font_family = ".SystemUIFont".into();
}
