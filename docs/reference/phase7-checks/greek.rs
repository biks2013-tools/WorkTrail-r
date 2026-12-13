use gpui_kit::component::button::*;
use gpui_kit::component::input::*;
use gpui_kit::*;

struct Hello {
    input: Entity<InputState>,
}

impl Render for Hello {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let typed = self.input.read(cx).value().to_string();
        div()
            .size_full()
            .flex()
            .flex_col()
            .gap_3()
            .p_4()
            .child("Γειά σου, κόσμε — Προσφορά: φάση 1 (άέήίόύώ ϊΐ ΰ)")
            .child(Button::new("ok").primary().label("Αποθήκευση"))
            .child(Input::new(&self.input))
            .child(format!("typed: {typed}"))
    }
}

fn main() {
    gpui_kit::application().run(|cx| {
        gpui_kit::init(cx);
        gpui_kit::open_window(WindowOptions::default(), cx, |window, cx| {
            let input = cx.new(|cx| InputState::new(window, cx).placeholder("Γράψε εδώ…"));
            cx.new(|_| Hello { input })
        })
        .detach_and_log_err(cx);
    });
}
