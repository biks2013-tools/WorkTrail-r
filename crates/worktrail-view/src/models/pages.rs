//! Port of app/Sources/WorktreeKit/Models.swift (the pages of a node: its workstreams and its story, the story's
//! export, pictures of a version)

use std::collections::BTreeMap;

use serde::Deserialize;

/// The answer of `workstream page`: where the page of a node's workstreams was written, and what it may ask for.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkstreamPage {
    pub node: String,
    /// The HTML page, in the tool's folder.
    pub file: String,
    /// When what is said about the workstreams was saved; None while only the tool's lines exist.
    #[serde(default)]
    pub saved: Option<String>,
    pub streams: i64,
    pub named: i64,
    pub versions: i64,
    /// The workstreams and versions the page was written with: what it may ask to hide or to show again.
    pub stream_ids: Vec<String>,
    pub version_ids: Vec<String>,
    /// The files the page may ask to open, and the keys of the emails it may ask to show.
    pub files: Vec<String>,
    pub emails: Vec<String>,
}

/// The answer of `story page`: where the page of a node's story is, and what it may ask the app for.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct StoryPage {
    pub node: String,
    /// The HTML page, in the tool's folder.
    pub file: String,
    /// False while nothing is written: the page then says so.
    pub written: bool,
    #[serde(default)]
    pub saved: Option<String>,
    /// The language the narrative was written in ("en", "el"); None while nothing is written.
    #[serde(default)]
    pub original: Option<String>,
    /// How many chapters each other language still lacks.
    #[serde(default)]
    pub untranslated: Option<BTreeMap<String, i64>>,
    pub chapters: Vec<StoryChapter>,
    pub coverage: StoryCoverage,
    /// The keys of the emails the page may ask to show, the files it may ask to open, the versions it may ask to see.
    pub emails: Vec<String>,
    pub files: Vec<String>,
    pub versions: Vec<String>,
}

/// `StoryPage.Chapter`
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct StoryChapter {
    pub id: String,
    pub title: String,
    pub from: String,
    pub to: String,
}

/// `StoryPage.Coverage`: how much of the node's mail the story covers, counted by the tool.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct StoryCoverage {
    pub emails: i64,
    pub cited: i64,
    /// Sent on days no chapter tells of; those after the last chapter are among them.
    pub outside: i64,
    pub after: i64,
    /// The last day the story tells of.
    #[serde(default)]
    pub through: Option<String>,
}

impl StoryPage {
    /// The languages a narrative can be read in, by their English names.
    pub const LANGUAGES: [(&'static str, &'static str); 2] = [("en", "English"), ("el", "Greek")];

    /// What the assistant is asked when the user wants the narrative in `language`; None for a language it does not
    /// have a name for.
    pub fn translation_request(&self, language: &str) -> Option<String> {
        let name = Self::LANGUAGES.iter().find(|(code, _)| *code == language)?.1;
        if !self.written || self.original.as_deref() == Some(language) {
            return None;
        }
        Some(format!(
            "Translate the project narrative of this case into {name}, chapter by chapter, keeping every reference as it is."
        ))
    }

    /// One line on where the story stands, for the section's heading.
    pub fn standing(&self) -> String {
        if !self.written {
            return if self.coverage.emails == 0 {
                "No saved emails to tell a narrative from yet.".to_string()
            } else {
                format!(
                    "No project narrative yet: {} saved email(s) to tell it from. Ask the assistant to write it.",
                    self.coverage.emails
                )
            };
        }
        let mut parts = vec![
            format!("{} chapter(s)", self.chapters.len()),
            format!("{} of {} emails cited", self.coverage.cited, self.coverage.emails),
        ];
        if self.coverage.after > 0 {
            parts.push(format!("{} email(s) after the last chapter", self.coverage.after));
        }
        parts.join(" · ")
    }

    /// What the assistant is asked, written for the user to send: to write the story, or to go on with it.
    pub fn request(&self) -> String {
        if !self.written {
            return "Write the project narrative of this case: its history as a narrative, from the first email to the last, in chapters, with references to the emails and the documents, showing how the documents and the information changed along the way.".to_string();
        }
        if self.coverage.after > 0 {
            return format!(
                "Go on with the project narrative of this case: tell what the {} email(s) that came after its last chapter add.",
                self.coverage.after
            );
        }
        "Read the project narrative of this case again against its emails and documents, and say what you would correct or add.".to_string()
    }
}

/// The answer of `story export`: the narrative as one HTML file to carry away.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct StoryExport {
    pub file: String,
    /// The emails the narrative points to that open in Outlook on the web, and those that have no address there.
    pub linked: i64,
    pub unlinked: i64,
}

/// The answer of `workstream pictures`: pages of one version as pictures, in the tool's folder.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct WorkstreamPictures {
    pub version: String,
    pub pictures: Vec<WorkstreamPicture>,
}

/// `WorkstreamPictures.Picture`
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct WorkstreamPicture {
    pub page: i64,
    /// None when the version has no such page.
    #[serde(default)]
    pub file: Option<String>,
}
