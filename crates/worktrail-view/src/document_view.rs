//! Port of app/Sources/WorktreeKit/DocumentView.swift.
//!
//! The Swift `json` properties give `[String: Any]` for `JSONSerialization`; here they give a `serde_json` map in
//! the same key order.

use serde_json::{Map, Number, Value};

use crate::swift::{count, is_boundary, prefix};

/// Where in the file the user is.
#[derive(Clone, Debug, PartialEq)]
pub enum Place {
    /// A PDF (or an Office document shown as one): the page or slide shown (1-based), of how many, its text, and
    /// what a page is called ("page" or "slide").
    Page { page: i64, of: i64, text: String, unit: String },
    /// A text file: the part in view, as fractions of the text (0…1), and that text.
    Part { from: f64, to: f64, text: String },
    /// Shown by Quick Look (Word, Excel, PowerPoint, pictures…): where in it is not known.
    Unknown,
}

impl Place {
    /// `.page(_:of:text:)`, with the unit "page".
    pub fn page(page: i64, of: i64, text: impl Into<String>) -> Place {
        Place::Page { page, of, text: text.into(), unit: "page".to_string() }
    }

    /// `.page(_:of:text:unit:)`.
    pub fn page_with_unit(page: i64, of: i64, text: impl Into<String>, unit: impl Into<String>) -> Place {
        Place::Page { page, of, text: text.into(), unit: unit.into() }
    }
}

/// What the user is looking at in a node's Documents or Files: which file, and where in it. Sent to the assistant.
#[derive(Clone, Debug, PartialEq)]
pub struct DocumentView {
    /// "documents" or "files".
    pub tab: String,
    pub name: String,
    /// The full path on disk.
    pub file: String,
    pub place: Place,
}

impl DocumentView {
    pub const TEXT_LIMIT: usize = 6_000;

    /// The Office documents shown page by page from a PDF that LibreOffice makes (`file render`).
    pub const PAGED: [&'static str; 9] = ["docx", "doc", "odt", "rtf", "pptx", "ppt", "odp", "key", "pages"];

    pub fn new(tab: impl Into<String>, name: impl Into<String>, file: impl Into<String>, place: Place) -> DocumentView {
        DocumentView { tab: tab.into(), name: name.into(), file: file.into(), place }
    }

    /// The part of a text between two fractions of its length, widened to whole lines and cut at `TEXT_LIMIT`.
    /// It is asked again whenever the user scrolls, so it never walks the whole text: the place is found by bytes,
    /// and the widening to a line's start and end stops after `TEXT_LIMIT` bytes (a text of one long line).
    ///
    /// Swift traps on a fraction that is not a number or infinite; here such a fraction counts as 0 or as the end.
    pub fn part(text: &str, from: f64, to: f64) -> String {
        if text.is_empty() {
            return String::new();
        }
        let utf8 = text.as_bytes();
        let count = utf8.len();
        let lower = ((from.min(to) * count as f64).floor() as i64).clamp(0, count as i64) as usize;
        let upper = ((from.max(to) * count as f64).ceil() as i64).min(count as i64).max(lower as i64) as usize;
        let mut start = lower;
        let mut end = upper;
        let mut steps = 0;
        while start > 0 && steps < Self::TEXT_LIMIT && utf8[start - 1] != 0x0A {
            start -= 1;
            steps += 1;
        }
        steps = 0;
        while end < count && steps < Self::TEXT_LIMIT && utf8[end] != 0x0A {
            end += 1;
            steps += 1;
        }
        // Not at a line's edge (the line is longer than the limit): to a whole character.
        while start > 0 && !is_boundary(text, start) {
            start -= 1;
        }
        while end < count && !is_boundary(text, end) {
            end += 1;
        }
        Self::cut(&text[start..end])
    }

    pub fn cut(text: &str) -> String {
        // The length in bytes first: counting the characters of a long text takes time, and this is asked often.
        if text.len() <= Self::TEXT_LIMIT || count(text) <= Self::TEXT_LIMIT {
            text.to_string()
        } else {
            format!("{}\n[… cut]", prefix(text, Self::TEXT_LIMIT))
        }
    }

    /// As sent to the assistant (`view` request).
    pub fn json(&self) -> Map<String, Value> {
        let mut out = Map::new();
        out.insert("tab".into(), Value::from(self.tab.as_str()));
        out.insert("name".into(), Value::from(self.name.as_str()));
        out.insert("file".into(), Value::from(self.file.as_str()));
        match &self.place {
            Place::Page { page, of, text, unit } => {
                out.insert("unit".into(), Value::from(unit.as_str()));
                out.insert("page".into(), Value::from(*page));
                out.insert("pages".into(), Value::from(*of));
                out.insert("text".into(), Value::from(DocumentView::cut(text)));
            }
            Place::Part { from, to, text } => {
                out.insert("from".into(), whole_number((from * 100.0).round()));
                out.insert("to".into(), whole_number((to * 100.0).round()));
                out.insert("text".into(), Value::from(text.as_str()));
            }
            Place::Unknown => {}
        }
        out
    }
}

/// A rounded `Double` as `JSONSerialization` writes it: `42`, not `42.0` (measured). Not a number or infinite
/// (which `JSONSerialization` refuses) gives null.
fn whole_number(value: f64) -> Value {
    if value.is_finite() && value.fract() == 0.0 && value.abs() < 9.0e15 {
        Value::from(value as i64)
    } else {
        Number::from_f64(value).map_or(Value::Null, Value::Number)
    }
}

/// One message of a `MailSelection` (Swift `MailSelection.Message`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MailSelectionMessage {
    pub node: String,
    pub key: String,
    pub subject: String,
    pub from: String,
    pub sent: Option<String>,
}

impl MailSelectionMessage {
    pub fn new(
        node: impl Into<String>,
        key: impl Into<String>,
        subject: impl Into<String>,
        from: impl Into<String>,
        sent: Option<String>,
    ) -> MailSelectionMessage {
        MailSelectionMessage { node: node.into(), key: key.into(), subject: subject.into(), from: from.into(), sent }
    }
}

/// The email, or the whole conversation, selected in a node's Emails tab: sent to the assistant so that "this
/// email" and "this conversation" mean it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MailSelection {
    /// "email" or "conversation".
    pub kind: String,
    /// Oldest first; one for an email.
    pub messages: Vec<MailSelectionMessage>,
}

impl MailSelection {
    pub fn new(kind: impl Into<String>, messages: Vec<MailSelectionMessage>) -> MailSelection {
        MailSelection { kind: kind.into(), messages }
    }

    pub fn json(&self) -> Map<String, Value> {
        let messages: Vec<Value> = self
            .messages
            .iter()
            .map(|m| {
                let mut out = Map::new();
                out.insert("node".into(), Value::from(m.node.as_str()));
                out.insert("key".into(), Value::from(m.key.as_str()));
                out.insert("subject".into(), Value::from(m.subject.as_str()));
                out.insert("from".into(), Value::from(m.from.as_str()));
                if let Some(sent) = &m.sent {
                    out.insert("sent".into(), Value::from(sent.as_str()));
                }
                Value::Object(out)
            })
            .collect();
        let mut out = Map::new();
        out.insert("kind".into(), Value::from(self.kind.as_str()));
        out.insert("messages".into(), Value::Array(messages));
        out
    }
}
