//! Port of app/Sources/WorktreeKit/TextContent.swift.

use std::path::Path;

use crate::markup::{Markdown, MarkdownBlock};
use crate::swift::{is_boundary, lowercased, path_extension, split_keeping_empty, trim_whitespaces_and_newlines};

/// A text file made ready to be shown: read and, for Markdown, parsed away from the main thread, so that choosing a
/// document never waits for its size (BUG-039). The views draw only what is in view of it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TextContent {
    /// The whole text.
    pub text: String,
    /// What a view that draws a text in one piece shows: all of it, or its start when the file is past `DRAW_LIMIT`.
    pub shown: String,
    /// The blocks of a Markdown file, in pieces small enough to be drawn one at a time; None for another kind.
    pub blocks: Option<Vec<MarkdownBlock>>,
}

impl TextContent {
    /// Past this many bytes a text drawn in one piece (plain text, code) shows its start only: one piece is laid out
    /// whole, and that takes the main thread.
    pub const DRAW_LIMIT: usize = 2_000_000;

    /// Whether `shown` is only the start of the text.
    pub fn is_cut(&self) -> bool {
        self.shown.len() < self.text.len()
    }

    /// `TextContent(name:text:)`, with the default draw limit.
    pub fn new(name: &str, text: impl Into<String>) -> TextContent {
        TextContent::with_draw_limit(name, text, TextContent::DRAW_LIMIT)
    }

    /// `TextContent(name:text:drawLimit:)`.
    pub fn with_draw_limit(name: &str, text: impl Into<String>, draw_limit: usize) -> TextContent {
        let text = text.into();
        let ext = lowercased(path_extension(name));
        if ext == "md" || ext == "markdown" {
            let blocks = Some(Markdown::pieces(Markdown::parse(&text)));
            TextContent { shown: text.clone(), text, blocks }
        } else {
            let shown = TextContent::start(&text, draw_limit).to_string();
            TextContent { text, shown, blocks: None }
        }
    }

    /// The file's text; empty when it cannot be read as UTF-8, as before.
    pub fn read(name: &str, file: impl AsRef<Path>) -> TextContent {
        TextContent::from_bytes(name, &std::fs::read(file).unwrap_or_default())
    }

    /// What `read` does with the file's bytes: UTF-8 without its byte order mark (as Foundation reads it), else empty.
    pub fn from_bytes(name: &str, bytes: &[u8]) -> TextContent {
        let bytes = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes);
        TextContent::new(name, std::str::from_utf8(bytes).unwrap_or_default())
    }

    /// The start of a text, at most `bytes` long, ended at a line's end when one is near and never inside a
    /// character.
    pub(crate) fn start(text: &str, bytes: usize) -> &str {
        let utf8 = text.as_bytes();
        if utf8.len() <= bytes {
            return text;
        }
        let mut end = bytes;
        // Back to the end of a line when there is one in the last part; else to a whole character.
        let mut back = end;
        let mut steps = 0;
        while back > 0 && steps < 20_000 && utf8[back - 1] != 0x0A {
            back -= 1;
            steps += 1;
        }
        if back > 0 && steps < 20_000 {
            return &text[..back];
        }
        while end > 0 && !is_boundary(text, end) {
            end -= 1;
        }
        &text[..end]
    }
}

impl Markdown {
    /// `pieces` with the Swift defaults: 60 items or rows, 300 lines of code, 8 000 bytes of a paragraph.
    pub fn pieces(blocks: Vec<MarkdownBlock>) -> Vec<MarkdownBlock> {
        Markdown::pieces_with(blocks, 60, 300, 8_000)
    }

    /// The blocks with the long ones (a list, a table, a quote of many parts, a code block of many lines, a
    /// paragraph of many thousands of characters) cut into several of the same kind, so that a view that draws
    /// blocks as they come into view never has one huge block to draw. A table's pieces repeat its header; a
    /// paragraph is cut at the end of a line or of a sentence. What people write is far under these sizes and stays
    /// whole.
    ///
    /// `limit` must be above 0 (Swift's `stride` traps on 0). As in Swift, a `paragraph` under 4 bytes can loop
    /// for ever on a text with multi-byte characters (see `cut`).
    pub fn pieces_with(blocks: Vec<MarkdownBlock>, limit: usize, code_lines: usize, paragraph: usize) -> Vec<MarkdownBlock> {
        let mut out = Vec::with_capacity(blocks.len());
        for block in blocks {
            match block {
                MarkdownBlock::List(items) if items.len() > limit => {
                    out.extend(items.chunks(limit).map(|chunk| MarkdownBlock::List(chunk.to_vec())));
                }
                MarkdownBlock::Table { header, rows } if rows.len() > limit => {
                    out.extend(rows.chunks(limit).map(|chunk| MarkdownBlock::Table { header: header.clone(), rows: chunk.to_vec() }));
                }
                MarkdownBlock::Code { language, text } if text.len() > code_lines * 20 => {
                    let lines = split_keeping_empty(&text, "\n");
                    if lines.len() <= code_lines {
                        out.push(MarkdownBlock::Code { language, text });
                        continue;
                    }
                    out.extend(lines.chunks(code_lines).map(|chunk| MarkdownBlock::Code { language: language.clone(), text: chunk.join("\n") }));
                }
                MarkdownBlock::Paragraph(text) if text.len() > paragraph => {
                    out.extend(Markdown::cut(&text, paragraph).into_iter().map(MarkdownBlock::Paragraph));
                }
                MarkdownBlock::Quote(inner) => {
                    let parts = Markdown::pieces_with(inner, limit, code_lines, paragraph);
                    if parts.len() > limit {
                        out.extend(parts.chunks(limit).map(|chunk| MarkdownBlock::Quote(chunk.to_vec())));
                    } else {
                        out.push(MarkdownBlock::Quote(parts));
                    }
                }
                other => out.push(other),
            }
        }
        out
    }

    /// A long text in parts of about `size` bytes, each ended at a line's end, else at a sentence's, else at a
    /// space.
    pub(crate) fn cut(text: &str, size: usize) -> Vec<String> {
        let bytes = text.as_bytes();
        let mut parts = Vec::new();
        let mut start = 0;
        while bytes.len() - start > size {
            let limit = start + size;
            let mut end: Option<usize> = None;
            // The last line end in the part; else the last sentence end; else the last space.
            for &wanted in b"\n. " {
                if end.is_some() {
                    break;
                }
                let mut i = limit;
                while i > start + size / 2 {
                    if bytes[i - 1] == wanted && (wanted != b'.' || bytes[i] == b' ') {
                        end = Some(i);
                        break;
                    }
                    i -= 1;
                }
            }
            let end = end.unwrap_or_else(|| {
                // No place to cut: at a whole character.
                let mut end = limit;
                while end > start && bytes[end] & 0xC0 == 0x80 {
                    end -= 1;
                }
                end
            });
            parts.push(trim_whitespaces_and_newlines(&String::from_utf8_lossy(&bytes[start..end])).to_string());
            start = end;
        }
        parts.push(trim_whitespaces_and_newlines(&String::from_utf8_lossy(&bytes[start..])).to_string());
        parts.retain(|part| !part.is_empty());
        parts
    }
}
