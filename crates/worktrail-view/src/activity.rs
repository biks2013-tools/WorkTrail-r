//! Port of app/Sources/WorktreeKit/Activity.swift
//!
//! The Swift gives every entry a new `UUID()` and, when the agent's time is missing, `Date()`: here both come
//! from the caller in a [`Fresh`]. Two entries are equal when their ids are, as in the Swift.

use jiff::Timestamp;
use jiff::tz::TimeZone;
use serde_json::Value;
use unicode_segmentation::UnicodeSegmentation;

use crate::loose::{self, Object};

/// What the Swift makes new for an entry: its id (a `UUID()` there) and the time now (`Date()`), used when the
/// agent's line has no time of its own.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Fresh {
    pub id: u64,
    pub now: Timestamp,
}

/// The kind of an entry (`ActivityEntry.Kind`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ActivityKind {
    Question,
    RunEnd,
    ToolStart,
    ToolEnd,
    Cli,
    ApprovalAsked,
    Approval,
    Refused,
    Extract,
    Usage,
    Error,
    Other,
}

impl ActivityKind {
    /// The Swift enum's raw value, as the copied log writes it.
    pub fn raw_value(self) -> &'static str {
        match self {
            Self::Question => "question",
            Self::RunEnd => "runEnd",
            Self::ToolStart => "toolStart",
            Self::ToolEnd => "toolEnd",
            Self::Cli => "cli",
            Self::ApprovalAsked => "approvalAsked",
            Self::Approval => "approval",
            Self::Refused => "refused",
            Self::Extract => "extract",
            Self::Usage => "usage",
            Self::Error => "error",
            Self::Other => "other",
        }
    }
}

/// One step of what the assistant did, for the Activity tab: a tool call and its result, a command of the CLI,
/// an approval, a document read by the app, or (added by the app) a question and the end of its answer.
#[derive(Clone, Debug)]
pub struct ActivityEntry {
    pub id: u64,
    pub at: Timestamp,
    pub kind: ActivityKind,
    /// One line: "read_email", "worktree email show @x 3", "Rename … — allowed".
    pub title: String,
    /// Everything else: the arguments, the result, the error.
    pub detail: String,
    /// None when the step has no outcome of its own.
    pub ok: Option<bool>,
    pub ms: Option<i64>,
    /// Ties a tool's end to its start.
    pub call_id: Option<String>,
    /// The conversation it belongs to (`tree`, `node:<id>`); None when not known.
    pub task: Option<String>,
}

impl PartialEq for ActivityEntry {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id
    }
}

impl Eq for ActivityEntry {}

impl ActivityEntry {
    /// An entry with no detail, outcome, time taken or call (the Swift initializer's defaults).
    pub fn new(fresh: Fresh, kind: ActivityKind, title: impl Into<String>) -> Self {
        ActivityEntry {
            id: fresh.id,
            at: fresh.now,
            kind,
            title: title.into(),
            detail: String::new(),
            ok: None,
            ms: None,
            call_id: None,
            task: None,
        }
    }

    fn with(
        mut self,
        detail: String,
        ok: Option<bool>,
        ms: Option<i64>,
        call_id: Option<String>,
    ) -> Self {
        self.detail = detail;
        self.ok = ok;
        self.ms = ms;
        self.call_id = call_id;
        self
    }

    /// An `activity` event of the agent.
    pub fn parse(object: &Object, fresh: Fresh) -> ActivityEntry {
        let string = |key: &str| loose::string(object.get(key)).unwrap_or("").to_string();
        let at = loose::string(object.get("at"))
            .and_then(|text| loose::iso_date(text, true))
            .unwrap_or(fresh.now);
        let start = Fresh {
            id: fresh.id,
            now: at,
        };
        let ms = loose::int(object.get("ms"));
        let ok = loose::bool(object.get("ok"));
        match string("kind").as_str() {
            "tool_start" => ActivityEntry::new(start, ActivityKind::ToolStart, string("name"))
                .with(json(object.get("args")), None, None, Some(string("id"))),
            "tool_end" => {
                let detail = if ok == Some(false) {
                    string("error")
                } else {
                    string("output")
                };
                ActivityEntry::new(start, ActivityKind::ToolEnd, string("name")).with(
                    detail,
                    ok,
                    ms,
                    Some(string("id")),
                )
            }
            "cli" => {
                let args = loose::strings(object.get("args"))
                    .unwrap_or_default()
                    .into_iter()
                    .map(quoted)
                    .collect::<Vec<_>>()
                    .join(" ");
                let mut detail = if ok == Some(false) {
                    string("error")
                } else {
                    String::new()
                };
                if ok != Some(false)
                    && let Some(bytes) = loose::int(object.get("bytes"))
                {
                    detail = format!("{bytes} bytes of output");
                }
                ActivityEntry::new(start, ActivityKind::Cli, format!("worktree {args}"))
                    .with(detail, ok, ms, None)
            }
            "approval_asked" => ActivityEntry::new(
                start,
                ActivityKind::ApprovalAsked,
                format!("Asks your yes: {}", string("summary")),
            ),
            "approval" => {
                let answer = string("answer");
                let ok = !answer.starts_with("deny");
                ActivityEntry::new(
                    start,
                    ActivityKind::Approval,
                    format!("{} — {answer}", string("summary")),
                )
                .with(String::new(), Some(ok), None, None)
            }
            "refused" => ActivityEntry::new(
                start,
                ActivityKind::Refused,
                format!("Not made (nobody to approve): {}", string("summary")),
            )
            .with(String::new(), Some(false), None, None),
            "extract" => ActivityEntry::new(
                start,
                ActivityKind::Extract,
                format!("The app reads {}", string("path")),
            ),
            "usage" => {
                // The tokens of the request that just ended, over all its calls of the model (P-205).
                let count = |key: &str| loose::int(object.get(key)).unwrap_or(0);
                let (sent, received) = (count("sent"), count("received"));
                if !(sent > 0 || received > 0) {
                    return ActivityEntry::new(
                        start,
                        ActivityKind::Usage,
                        "Tokens: the model's service gave no count",
                    );
                }
                let mut detail = vec![
                    format!("{} tokens sent to the model", grouped(sent)),
                    format!("{} tokens received from it", grouped(received)),
                ];
                if count("cacheRead") > 0 {
                    detail.push(format!(
                        "of those sent, {} were read from the model's cache",
                        grouped(count("cacheRead"))
                    ));
                }
                if count("cacheWrite") > 0 {
                    detail.push(format!(
                        "of those sent, {} were written to the model's cache",
                        grouped(count("cacheWrite"))
                    ));
                }
                if let Some(cost) = loose::double(object.get("cost")).filter(|cost| *cost > 0.0) {
                    detail.push(format!("cost at the catalog's price: ${cost:.4}"));
                }
                ActivityEntry::new(
                    start,
                    ActivityKind::Usage,
                    format!(
                        "Tokens: {} sent, {} received",
                        grouped(sent),
                        grouped(received)
                    ),
                )
                .with(detail.join("\n"), None, None, None)
            }
            _ => ActivityEntry::new(start, ActivityKind::Other, string("kind")).with(
                json(Some(&Value::Object(object.clone()))),
                None,
                None,
                None,
            ),
        }
    }

    /// The whole log as text, for copying. The clock is read in `zone` (the Mac's time zone in the Swift).
    pub fn text(entries: &[ActivityEntry], zone: &TimeZone) -> String {
        entries
            .iter()
            .map(|entry| {
                let clock = zone.to_datetime(entry.at).strftime("%H:%M:%S").to_string();
                let mut line = format!("{clock}  {}  {}", entry.kind.raw_value(), entry.title);
                if let Some(ms) = entry.ms {
                    line += &format!("  ({ms} ms)");
                }
                if entry.ok == Some(false) {
                    line += "  FAILED";
                }
                if !entry.detail.is_empty() {
                    line += "\n";
                    line += &lines(&entry.detail)
                        .iter()
                        .map(|part| format!("    {part}"))
                        .collect::<Vec<_>>()
                        .join("\n");
                }
                line
            })
            .collect::<Vec<_>>()
            .join("\n")
    }
}

/// The text cut at every "\n" that is a whole character, keeping empty parts: Swift's
/// `split(separator: "\n", omittingEmptySubsequences: false)`, where "\r\n" is one character and not a cut.
fn lines(text: &str) -> Vec<&str> {
    let mut parts = Vec::new();
    let mut start = 0;
    for (index, grapheme) in text.grapheme_indices(true) {
        if grapheme == "\n" {
            parts.push(&text[start..index]);
            start = index + 1;
        }
    }
    parts.push(&text[start..]);
    parts
}

/// 54468 as "54,468", the same whatever the Mac's region.
/// As in the Swift, a negative number is grouped with its sign as a digit: -123456 gives "-,123,456".
fn grouped(number: i64) -> String {
    let mut digits: Vec<char> = number.to_string().chars().collect();
    let mut out = String::new();
    while digits.len() > 3 {
        let tail: String = digits[digits.len() - 3..].iter().collect();
        out = format!(",{tail}{out}");
        digits.truncate(digits.len() - 3);
    }
    digits.into_iter().collect::<String>() + &out
}

/// The value as pretty JSON with sorted keys; "" when it is not an object or an array.
fn json(value: Option<&Value>) -> String {
    value.and_then(loose::pretty_sorted).unwrap_or_default()
}

/// An argument as it would be typed: in quotes when it is empty or has a space or a quote in it.
/// The test is on whole characters (grapheme clusters), as Swift's `Character` is.
fn quoted(arg: &str) -> String {
    let needs = arg.is_empty()
        || arg
            .graphemes(true)
            .any(|g| g == " " || g == "\"" || g == "'");
    if needs {
        format!("\"{}\"", arg.replace('"', "\\\""))
    } else {
        arg.to_string()
    }
}
