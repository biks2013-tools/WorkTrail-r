//! Port of app/Sources/WorktreeKit/Assistant.swift: `PastConversation`, `AssistantEvent`, `AssistantLine`.
//!
//! The agent's lines are read loosely, as the Swift reads them with `JSONSerialization` and `as?` casts
//! (see `crate::loose`). An `activity` line needs a [`Fresh`] (the entry's id and the time now).

use jiff::Timestamp;

use crate::activity::{ActivityEntry, Fresh};
use crate::loose::{self, Object};

/// An earlier conversation of a node, kept by the assistant until the user deletes it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PastConversation {
    pub id: i64,
    /// Its first question.
    pub title: String,
    pub questions: i64,
    pub started: Option<Timestamp>,
    pub ended: Option<Timestamp>,
}

impl PastConversation {
    /// None without a numeric `id`. The times are read only with fractions of a second (as the Swift's formatter).
    pub fn from_json(json: &Object) -> Option<PastConversation> {
        let id = loose::int(json.get("id"))?;
        let date =
            |key: &str| loose::string(json.get(key)).and_then(|text| loose::iso_date(text, true));
        Some(PastConversation {
            id,
            title: loose::string(json.get("title")).unwrap_or("").to_string(),
            questions: loose::int(json.get("questions")).unwrap_or(0),
            started: date("started"),
            ended: date("ended"),
        })
    }
}

/// One thing said in a conversation (`AssistantEvent.HistoryItem`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HistoryItem {
    pub from_user: bool,
    pub text: String,
    /// When it was asked or answered; None when not recorded (before 2026-11-23).
    pub at: Option<Timestamp>,
    /// For a question: the node's status then ("" for none); None when not recorded.
    pub status: Option<String>,
}

impl HistoryItem {
    pub fn new(from_user: bool, text: impl Into<String>) -> Self {
        HistoryItem {
            from_user,
            text: text.into(),
            at: None,
            status: None,
        }
    }
}

/// One line the agent printed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AssistantEvent {
    Ready {
        provider: String,
        model: String,
    },
    Opened {
        key: String,
        history: Vec<HistoryItem>,
    },
    /// A conversation that was attached is the one shown now: the app has what was said. `running`: its answer is
    /// being written.
    Shown {
        key: String,
        running: bool,
    },
    RunStart,
    Tool {
        name: String,
    },
    /// How far a long tool is, in words (the assistant's `progress` event).
    Progress {
        text: String,
    },
    Text {
        delta: String,
        reset: bool,
    },
    RunEnd {
        failure: Option<String>,
        answer: Option<String>,
    },
    Extract {
        id: String,
        path: String,
    },
    /// `once`: asked every time (sending an email): no "Allow All" for it.
    /// `web`: going out to the web (a search, a page): allowed once, or for the rest of the conversation.
    Confirm {
        id: String,
        summary: String,
        once: bool,
        web: bool,
    },
    Changed,
    /// The assistant asks for a new main window on a node (its id): its `open_windows` (P-200).
    Window {
        node: String,
    },
    Past(Vec<PastConversation>),
    /// The open conversation now goes on about another node (its id; None: the whole tree).
    Transferred {
        to: Option<String>,
    },
    Activity(ActivityEntry),
    Error(String),
    Fatal(String),
}

impl AssistantEvent {
    /// An ISO 8601 time with or without fractions of a second.
    pub fn date(value: Option<&serde_json::Value>) -> Option<Timestamp> {
        let text = loose::string(value)?;
        loose::iso_date(text, true).or_else(|| loose::iso_date(text, false))
    }

    /// None for a line that is not a JSON object, has no `type`, or is of a type the app does not know
    /// (`refused`, which the agent prints only when no app is there, is one).
    pub fn parse(line: &str, fresh: Fresh) -> Option<AssistantEvent> {
        let object = loose::object(line)?;
        Self::from_object(&object, fresh)
    }

    fn from_object(object: &Object, fresh: Fresh) -> Option<AssistantEvent> {
        let kind = loose::string(object.get("type"))?;
        let string = |key: &str| loose::string(object.get(key)).unwrap_or("").to_string();
        Some(match kind {
            "ready" => AssistantEvent::Ready {
                provider: string("provider"),
                model: string("model"),
            },
            "opened" => {
                let history = loose::dicts(object.get("history"))
                    .unwrap_or_default()
                    .into_iter()
                    .map(|item| HistoryItem {
                        from_user: loose::string(item.get("role")) == Some("user"),
                        text: loose::string(item.get("text")).unwrap_or("").to_string(),
                        at: AssistantEvent::date(item.get("at")),
                        status: item
                            .contains_key("status")
                            .then(|| loose::string(item.get("status")).unwrap_or("").to_string()),
                    })
                    .collect();
                if loose::bool(object.get("live")) == Some(true) {
                    return Some(AssistantEvent::Shown {
                        key: string("key"),
                        running: loose::bool(object.get("running")).unwrap_or(false),
                    });
                }
                AssistantEvent::Opened {
                    key: string("key"),
                    history,
                }
            }
            "run_start" => AssistantEvent::RunStart,
            "tool" => AssistantEvent::Tool {
                name: string("name"),
            },
            "progress" => AssistantEvent::Progress {
                text: string("text"),
            },
            "text" => AssistantEvent::Text {
                delta: string("delta"),
                reset: loose::bool(object.get("reset")).unwrap_or(false),
            },
            "run_end" => AssistantEvent::RunEnd {
                failure: loose::string(object.get("failure")).map(str::to_string),
                answer: loose::string(object.get("answer")).map(str::to_string),
            },
            "extract" => AssistantEvent::Extract {
                id: string("id"),
                path: string("path"),
            },
            "confirm" => AssistantEvent::Confirm {
                id: string("id"),
                summary: string("summary"),
                once: loose::bool(object.get("once")).unwrap_or(false),
                web: loose::bool(object.get("web")).unwrap_or(false),
            },
            "changed" => AssistantEvent::Changed,
            "window" => AssistantEvent::Window {
                node: string("node"),
            },
            "activity" => AssistantEvent::Activity(ActivityEntry::parse(object, fresh)),
            "transferred" => AssistantEvent::Transferred {
                to: loose::dict(object.get("focus"))
                    .and_then(|focus| loose::string(focus.get("id")))
                    .map(str::to_string),
            },
            "past" => AssistantEvent::Past(
                loose::dicts(object.get("items"))
                    .unwrap_or_default()
                    .into_iter()
                    .filter_map(PastConversation::from_json)
                    .collect(),
            ),
            "error" => AssistantEvent::Error(string("message")),
            "fatal" => AssistantEvent::Fatal(string("message")),
            _ => return None,
        })
    }
}

/// One line of the agent with the conversation it belongs to: several conversations are written at the same time.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AssistantLine {
    /// `tree` or `node:<id>`; None for what belongs to no conversation (ready, changed, extract, fatal).
    pub key: Option<String>,
    /// The node of an `opened` conversation, as the agent knows it (a conversation the app did not open itself).
    pub node_path: Option<String>,
    pub event: AssistantEvent,
}

impl AssistantLine {
    /// The line shows that the answer of its conversation is going on: text, a tool, a command, progress, a
    /// question to the user. Not what answers the app's own requests (opened, past, a failure), and never a line
    /// that names no conversation (the tree changed, a document to read): those say nothing about one task.
    pub fn is_sign_of_life(&self) -> bool {
        if self.key.is_none() {
            return false;
        }
        matches!(
            self.event,
            AssistantEvent::RunStart
                | AssistantEvent::Tool { .. }
                | AssistantEvent::Progress { .. }
                | AssistantEvent::Text { .. }
                | AssistantEvent::Activity(_)
                | AssistantEvent::Confirm { .. }
        )
    }

    pub fn parse(line: &str, fresh: Fresh) -> Option<AssistantLine> {
        let object = loose::object(line)?;
        let event = AssistantEvent::from_object(&object, fresh)?;
        // A conversation that moved says where it was (`from`) and where it went; the line is about the first.
        let key_field = if matches!(event, AssistantEvent::Transferred { .. }) {
            "from"
        } else {
            "key"
        };
        let key = loose::string(object.get(key_field)).map(str::to_string);
        let node_path = loose::dict(object.get("focus"))
            .and_then(|focus| loose::string(focus.get("path")))
            .map(str::to_string);
        Some(AssistantLine {
            key,
            node_path,
            event,
        })
    }
}
