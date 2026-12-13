//! The commands of the web: `web search`, `web read`. Ports of their handlers in src/main.ts.

use super::Context;
use crate::errors::Result;
use crate::web;
use serde_json::Value;

pub use crate::web::SearchOptions;

/// Asks the search service: titles, addresses and snippets. The query is the only thing of the user's sent.
pub fn search(cx: &Context, query: &str, options: &SearchOptions) -> Result<Value> {
    web::web_search(cx.config, cx.web, query, options)
}

/// The text of one page of the web, read from its site directly; only a public http(s) address is read.
pub fn read(cx: &Context, url: &str) -> Result<Value> {
    web::web_read(cx.config, cx.web, cx.pdf, url)
}

/// What the vectors taken from upstream hold this port to (crates/worktrail-core/tests/web_vectors.rs).
pub mod parts {
    /// Whether an address, as text, is one of the public network.
    pub fn public_address(address: &str) -> bool {
        crate::web::public_address(address)
    }

    /// The title and the text of an HTML page found at `base`.
    pub fn html_text(html: &str, base: &str) -> (String, String) {
        let page = crate::web::html_text(html, base);
        (page.title, page.text)
    }

    /// The text of bytes whose encoding a label names; no label: UTF-8.
    pub fn text_of(body: &[u8], label: Option<&str>) -> String {
        crate::web::text_of(body, label)
    }

    /// An address as `new URL(given, base)` reads it; none where that throws.
    pub fn url_parts(given: &str, base: Option<&str>) -> Option<[String; 7]> {
        crate::web::url_parts(given, base)
    }
}
