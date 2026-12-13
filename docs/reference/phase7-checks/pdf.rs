//! Check 2 of phase 7: a PDF shown as its pages' pictures, with the page in view known as it scrolls.
use gpui_kit::*;
use std::io::Write;
use std::path::PathBuf;

struct Pdf {
    pages: Vec<PathBuf>,
    scroll: ScrollHandle,
    in_view: usize,
    log: std::fs::File,
}

impl Pdf {
    /// The page that holds the middle of what is seen.
    fn page_in_view(&self) -> Option<usize> {
        let view = self.scroll.bounds();
        let middle = view.origin.y + view.size.height / 2. - self.scroll.offset().y;
        (0..self.pages.len()).find(|ix| self.scroll.bounds_for_item(*ix).is_some_and(|item| item.origin.y <= middle && middle < item.origin.y + item.size.height))
    }
}

impl Render for Pdf {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if let Some(page) = self.page_in_view().filter(|page| *page + 1 != self.in_view) {
            self.in_view = page + 1;
            let _ = writeln!(self.log, "page in view: {} (offset {:?})", self.in_view, self.scroll.offset().y);
        }
        // The bounds are known after a frame: look again on the next one while the view scrolls.
        let _ = writeln!(self.log, "frame: offset {:?} item3 {:?}", self.scroll.offset().y, self.scroll.bounds_for_item(3).map(|b| b.origin.y));
        cx.on_next_frame(window, |_, _, cx| cx.notify());
        div().size_full().flex().flex_col()
            .child(div().p_2().child(format!("Σελίδα {} από {}", self.in_view, self.pages.len())))
            .child(div().id("pages").flex_1().min_h_0().overflow_y_scroll().track_scroll(&self.scroll).bg(rgb(0xd4d4d8))
                .children(self.pages.iter().enumerate().map(|(ix, path)| div().id(("page", ix)).p_2().child(img(path.clone()).w(px(700.)).h(px(906.))))))
    }
}

fn main() {
    let dir = PathBuf::from(std::env::args().nth(1).expect("the pictures' folder"));
    let log = PathBuf::from(std::env::args().nth(2).expect("a log file"));
    let mut pages: Vec<PathBuf> = std::fs::read_dir(&dir).unwrap().map(|e| e.unwrap().path()).filter(|p| p.extension().is_some_and(|e| e == "png")).collect();
    pages.sort();
    gpui_kit::application().run(move |cx| {
        gpui_kit::init(cx);
        gpui_kit::open_window(WindowOptions::default(), cx, move |_, cx| cx.new(|_| Pdf { pages, scroll: ScrollHandle::new(), in_view: 0, log: std::fs::File::create(&log).unwrap() })).detach_and_log_err(cx);
    });
}
