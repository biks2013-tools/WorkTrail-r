//! Markdown drawn by the kit's view, made safe for text that is not trusted: a note, a file of the node (an attachment
//! may be one), an answer the assistant wrote from emails. The view on its own would fetch every image by its address
//! (a remote picture tells its sender the text was read) and hand every link to the system, whatever its scheme. Here
//! no image is fetched (a picture is not drawn), raw HTML is not read, a link that is not a web or mail address is
//! plain text, and a web or mail address goes to the window (`OpenLink`), which opens it through `Workspace::open_link`.

use gpui_kit::base::text::TextView;
use gpui_kit::*;
use std::sync::{Arc, OnceLock};

/// A link of a Markdown text was clicked: the window opens it if it is a web or mail address.
#[derive(Clone, PartialEq, Debug, Action)]
#[action(namespace = worktrail, no_json)]
pub struct OpenLink {
    pub url: SharedString,
}

/// A picture of one transparent pixel: what an image of a Markdown text is drawn as. Nothing is fetched or read.
fn no_picture() -> ImageSource {
    static PIXEL: OnceLock<Arc<Image>> = OnceLock::new();
    const PNG: &[u8] = &[
        0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48, 0x44, 0x52, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00, 0x00, 0x1F, 0x15, 0xC4,
        0x89, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x44, 0x41, 0x54, 0x78, 0x9C, 0x63, 0x60, 0x00, 0x02, 0x00, 0x00, 0x05, 0x00, 0x01, 0xE9, 0xFA, 0xDC, 0xD8, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45, 0x4E, 0x44,
        0xAE, 0x42, 0x60, 0x82,
    ];
    ImageSource::Image(PIXEL.get_or_init(|| Arc::new(Image::from_bytes(ImageFormat::Png, PNG.to_vec()))).clone())
}

/// A web or mail address, the only links a text of this kind may give.
pub fn followed(url: &str) -> bool {
    worktrail_view::places::openable_link(url)
}

/// The view of a Markdown text that is not trusted.
pub fn view(id: impl Into<ElementId>, text: impl Into<SharedString>) -> TextView {
    // Its text can be selected and copied, as the Swift app's.
    TextView::markdown(id, text)
        .selectable(true)
        .markdown_raw_html(false)
        .image_source(|_| no_picture())
        .link(|link, _| followed(&link.url).then(|| link.clone()))
        .on_link_click(|url, _, window, cx| {
            if followed(url) {
                window.dispatch_action(Box::new(OpenLink { url: url.clone() }), cx);
            }
        })
}
