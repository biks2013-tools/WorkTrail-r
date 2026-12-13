//! Port of what the app answers to its two HTML pages (app/Sources/worktree-app: `AppModel.answer(_:of:)`,
//! `WorkstreamsTab.answer`, the handler of `StoryTab`). A page shows text of emails and attachments, and the
//! narrative is a model's text: none of it is trusted. So a request of a page is read here into one of a fixed
//! list of things the app may do, and only for what the command that wrote the page listed for it (`files`,
//! `versions`, `emails`, `streamIds`, `versionIds`). Anything else is `Nothing`. A new request of a page must be
//! added here, with its check and its test.

use crate::models::{StoryPage, WorkstreamPage, WorkstreamPictures};
use serde_json::{Map, Value, json};

type Message = Map<String, Value>;

fn text<'a>(message: &'a Message, key: &str) -> Option<&'a str> {
    message.get(key).and_then(Value::as_str)
}

/// A list of texts; a list with anything else in it is no list (Swift's `as? [String]`).
fn texts(message: &Message, key: &str) -> Option<Vec<String>> {
    message.get(key)?.as_array()?.iter().map(|one| one.as_str().map(str::to_string)).collect()
}

fn flag(message: &Message, key: &str) -> Option<bool> {
    message.get(key).and_then(Value::as_bool)
}

fn whole(value: &Value) -> Option<i64> {
    value.as_i64().or_else(|| value.as_f64().filter(|n| n.fract() == 0.0).map(|n| n as i64))
}

/// What the page of the Project Narrative may ask for.
#[derive(Debug, Clone, PartialEq)]
pub enum StoryRequest {
    /// Marks one attachment as a document of the node or takes the mark away; the page is told `ok` under `reply`.
    /// `file` none: the page named a file it was not written with (or several): the answer is "not done".
    Mark { reply: String, file: Option<String>, document: bool },
    /// The attachment's History.
    Archive { reply: String, file: Option<String>, archived: bool },
    /// The History of Documents.
    DocumentHistory { reply: String, file: Option<String>, archived: bool },
    /// Hides versions on the canvas of workstreams or shows them again; none when the page named one it does not hold.
    Hide { reply: String, versions: Option<Vec<String>>, hidden: bool },
    /// The language the user reads the narrative in: the app's memory.
    Language(String),
    /// A translation is asked of the assistant: the words are the app's, put in its input.
    Translate(String),
    /// How the list of chapters stands, as the app remembers it ("width:closed").
    Nav(String),
    /// An email shown over the page (its id: node|key).
    ShowEmail(String),
    /// A version shown among the workstreams.
    ShowVersion(String),
    OpenFile(String),
    Nothing,
}

pub fn story_request(message: &Message, page: &StoryPage) -> StoryRequest {
    // Only a file the tool listed for this page, and one at a time.
    let one = |files: &[String]| (files.len() == 1 && page.files.contains(&files[0])).then(|| files[0].clone());
    let reply = text(message, "id");
    if let (Some(files), Some(document), Some(reply)) = (texts(message, "mark"), flag(message, "document"), reply) {
        return StoryRequest::Mark { reply: reply.to_string(), file: one(&files), document };
    }
    if let (Some(files), Some(archived), Some(reply)) = (texts(message, "archive"), flag(message, "on"), reply) {
        return StoryRequest::Archive { reply: reply.to_string(), file: one(&files), archived };
    }
    if let (Some(files), Some(archived), Some(reply)) = (texts(message, "documentHistory"), flag(message, "on"), reply) {
        return StoryRequest::DocumentHistory { reply: reply.to_string(), file: one(&files), archived };
    }
    if let (Some(ids), Some(hidden), Some(reply)) = (texts(message, "hide"), flag(message, "on"), reply) {
        let all = ids.iter().all(|id| page.versions.contains(id));
        return StoryRequest::Hide { reply: reply.to_string(), versions: all.then_some(ids), hidden };
    }
    if let Some(language) = text(message, "language").filter(|language| StoryPage::LANGUAGES.iter().any(|(code, _)| code == language)) {
        return StoryRequest::Language(language.to_string());
    }
    if let Some(request) = text(message, "translate").and_then(|language| page.translation_request(language)) {
        return StoryRequest::Translate(request);
    }
    if let Some(nav) = message.get("nav").and_then(Value::as_object)
        && let (Some(width), Some(closed)) = (nav.get("width").and_then(whole), nav.get("closed").and_then(Value::as_bool))
    {
        return StoryRequest::Nav(format!("{}:{}", width.clamp(160, 600), u8::from(closed)));
    }
    // What the story's text can ask by a click on a link: nothing here changes the tree.
    if let Some(key) = text(message, "email").filter(|key| page.emails.iter().any(|one| one == key)) {
        return StoryRequest::ShowEmail(format!("{}|{key}", page.node));
    }
    if let Some(version) = text(message, "version").filter(|version| page.versions.iter().any(|one| one == version)) {
        return StoryRequest::ShowVersion(version.to_string());
    }
    if let Some(file) = text(message, "open").filter(|file| page.files.iter().any(|one| one == file)) {
        return StoryRequest::OpenFile(file.to_string());
    }
    StoryRequest::Nothing
}

/// What the page of workstreams may ask for.
#[derive(Debug, Clone, PartialEq)]
pub enum WorkstreamRequest {
    /// Pages of versions as pictures (`workstream pictures`): for each version the pages asked.
    Pictures { reply: String, asked: Vec<(String, Vec<i64>)> },
    /// The page already drew hidden ones or left them out; the app remembers the choice.
    ShowHidden(bool),
    /// The workstreams drawn tall: only those the page was written with are remembered.
    Tall(Vec<String>),
    /// Hides workstreams and versions or shows them again; none when the page named one it does not hold.
    Hide { reply: String, ids: Option<Vec<String>>, hidden: bool },
    /// Marks attachments as documents or takes the mark away, then the page is drawn again on `version`.
    Mark { files: Vec<String>, document: bool, version: Option<String> },
    /// To History at once.
    Archive { files: Vec<String>, version: Option<String> },
    /// To History after the user's yes: the earlier versions of a document.
    ConfirmArchive { files: Vec<String>, versions: i64, name: String, version: Option<String> },
    Unarchive { files: Vec<String>, version: Option<String> },
    OpenFile(String),
    /// The email a version came with, in the Emails tab (its id: node|key).
    ShowEmail(String),
    Nothing,
}

pub fn workstream_request(message: &Message, page: &WorkstreamPage) -> WorkstreamRequest {
    if let (Some(wanted), Some(reply)) = (message.get("pictures").and_then(Value::as_array), text(message, "id"))
        && wanted.iter().all(Value::is_object)
    {
        let mut asked: Vec<(String, Vec<i64>)> = Vec::new();
        for one in wanted {
            let (Some(version), Some(n)) = (one.get("version").and_then(Value::as_str), one.get("page").and_then(whole)) else { continue };
            match asked.iter_mut().find(|(known, _)| known == version) {
                Some((_, pages)) => pages.push(n),
                None => asked.push((version.to_string(), vec![n])),
            }
        }
        return WorkstreamRequest::Pictures { reply: reply.to_string(), asked };
    }
    if let Some(shown) = flag(message, "showHidden") {
        return WorkstreamRequest::ShowHidden(shown);
    }
    if let Some(ids) = texts(message, "tall") {
        let mut kept: Vec<String> = ids.into_iter().filter(|id| page.stream_ids.contains(id)).collect();
        kept.sort();
        kept.dedup();
        return WorkstreamRequest::Tall(kept);
    }
    if let (Some(ids), Some(hidden), Some(reply)) = (texts(message, "hide"), flag(message, "on"), text(message, "id")) {
        let all = ids.iter().all(|id| page.stream_ids.contains(id) || page.version_ids.contains(id));
        return WorkstreamRequest::Hide { reply: reply.to_string(), ids: all.then_some(ids), hidden };
    }
    let version = text(message, "version").map(str::to_string);
    let listed = |files: Vec<String>| files.into_iter().filter(|file| page.files.contains(file)).collect::<Vec<_>>();
    if let (Some(files), Some(document)) = (texts(message, "mark"), flag(message, "document")) {
        return WorkstreamRequest::Mark { files: listed(files), document, version };
    }
    if let Some(files) = texts(message, "archive") {
        let files = listed(files);
        if files.is_empty() {
            return WorkstreamRequest::Nothing;
        }
        let earlier = message.get("versions").and_then(whole).unwrap_or(0);
        return if earlier > 0 {
            WorkstreamRequest::ConfirmArchive { files, versions: earlier, name: text(message, "name").unwrap_or("").to_string(), version }
        } else {
            WorkstreamRequest::Archive { files, version }
        };
    }
    if let Some(files) = texts(message, "unarchive") {
        return WorkstreamRequest::Unarchive { files: listed(files), version };
    }
    if let Some(file) = text(message, "open").filter(|file| page.files.iter().any(|one| one == file)) {
        return WorkstreamRequest::OpenFile(file.to_string());
    }
    if let Some(key) = text(message, "email").filter(|key| page.emails.iter().any(|one| one == key)) {
        return WorkstreamRequest::ShowEmail(format!("{}|{key}", page.node));
    }
    WorkstreamRequest::Nothing
}

/// The pictures the tool drew, named to the page by where they are from it: only files in the page's own folder.
pub fn pictures_for_page(page_file: &str, version: &str, drawn: &WorkstreamPictures) -> Vec<Value> {
    let folder = match page_file.rfind('/') {
        Some(at) => &page_file[..=at],
        None => return Vec::new(),
    };
    drawn
        .pictures
        .iter()
        .filter_map(|picture| {
            let relative = picture.file.as_deref()?.strip_prefix(folder)?;
            Some(json!({ "version": version, "page": picture.page, "src": relative }))
        })
        .collect()
}

/// The question before the earlier versions of a document go to History.
pub fn archive_question(versions: i64, name: &str) -> String {
    format!("Move the {versions} earlier version(s) of “{name}” to History?")
}
