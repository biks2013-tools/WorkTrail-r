//! Port of app/Sources/WorktreeKit/Models.swift (meetings: linked and available recordings, and their order)

use serde::Deserialize;

use crate::order;

/// A row of `meeting list`
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LinkedMeeting {
    pub node: String,
    pub state: String,
    #[serde(default)]
    pub title: Option<String>,
    pub date: String,
    pub folder: String,
    #[serde(default)]
    pub path: Option<String>,
    #[serde(default)]
    pub transcript: Option<String>,
    /// The files of what was said: one, or the microphone's and the system's side.
    #[serde(default)]
    pub transcripts: Option<Vec<String>>,
    /// The node whose folder holds the recording (moved there); None while it is in the meetings folder.
    #[serde(default)]
    pub held_by: Option<String>,
    #[serde(default)]
    pub minutes: Option<String>,
    #[serde(default)]
    pub attachments: Option<i64>,
    pub stem: String,
    #[serde(default)]
    pub note: Option<String>,
    #[serde(default)]
    pub candidates: Option<Vec<String>>,
}

impl LinkedMeeting {
    pub fn id(&self) -> String {
        format!("{}|{}|{}", self.node, self.folder, self.stem)
    }

    pub fn name(&self) -> String {
        self.title.as_ref().map_or_else(|| self.folder.clone(), |title| title.replace('-', " "))
    }

    /// The folder's name when the row shows something else, to match it with the Finder.
    pub fn folder_line(&self) -> Option<String> {
        (self.name() != self.folder).then(|| self.folder.clone())
    }
}

/// The order recordings are listed in: by their time, oldest or newest first. Kept by the app
/// (`view.meetings.newestFirst`), the same in a node's Meetings and in the sheet that links them.
pub struct MeetingOrder;

impl MeetingOrder {
    pub const KEY: &'static str = "view.meetings.newestFirst";

    /// `date` is each one's time as the CLI gives it (ISO text, so it sorts as text, Swift's `<`); equal times keep
    /// their order.
    pub fn sorted<T: Clone>(items: &[T], newest_first: bool, date: impl Fn(&T) -> String) -> Vec<T> {
        let mut keyed: Vec<(usize, String, &T)> =
            items.iter().enumerate().map(|(offset, item)| (offset, date(item), item)).collect();
        keyed.sort_by(|a, b| {
            order::by_less(a, b, |a, b| {
                if a.1 == b.1 {
                    return a.0 < b.0;
                }
                let less = order::swift(&a.1, &b.1).is_lt();
                if newest_first { !less } else { less }
            })
        });
        keyed.into_iter().map(|(_, _, item)| item.clone()).collect()
    }
}

/// A row of `meeting available`
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AvailableMeeting {
    pub date: String,
    #[serde(default)]
    pub title: Option<String>,
    pub folder: String,
    #[serde(default)]
    pub calendar: Option<String>,
    pub has_minutes: bool,
    pub linked_in: Vec<String>,
    /// The node whose folder holds the recording; None while it is in the meetings folder.
    #[serde(default)]
    pub held_by: Option<String>,
}

impl AvailableMeeting {
    pub fn id(&self) -> &str {
        &self.folder
    }

    pub fn name(&self) -> String {
        self.calendar
            .clone()
            .or_else(|| self.title.as_ref().map(|title| title.replace('-', " ")))
            .unwrap_or_else(|| self.folder.clone())
    }

    pub fn folder_line(&self) -> Option<String> {
        (self.name() != self.folder).then(|| self.folder.clone())
    }
}
