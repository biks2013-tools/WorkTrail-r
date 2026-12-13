//! Port of src/meetings.ts: untype's meeting folders, the links a node keeps to them, where a linked meeting is
//! after a rename, and the one command that moves a recording's folder.

use crate::errors::{Error, Result};
use crate::json::{read_json, read_object, write_json};
use crate::paths::{basename, exists, is_absolute, join, join_all, resolve};
use crate::ports::{Programs, iso_of};
use crate::store::{Cx, MEETINGS_DIR, TreeNode, list_dirs, to_trash};
use crate::text::{compare, js_re, js_trim, norm, safe_name, utf16_len, utf16_slice};
use serde_json::{Value, json};
use worktrail_contract::Object;

/// File-name endings of untype / ntakker recordings; what is left in front is the recording's stem.
const SUFFIXES: [&str; 13] = [
    ".microphone.transcript.jsonl",
    ".system.transcript.jsonl",
    ".transcript.original.txt",
    ".transcript.txt",
    ".transcript.jsonl",
    ".segments.jsonl",
    ".attachments.json",
    ".studio.json",
    ".minutes.md",
    ".m4a.questions.jsonl",
    ".mic.m4a",
    ".system.m4a",
    ".m4a",
];

#[derive(Debug, Clone)]
pub struct Meeting {
    pub folder: String,
    pub path: String,
    pub stem: String,
    pub title: Option<String>,
    /// Local time taken from the folder name (`yyyy-MM-ddTHH:mm`), else the folder's creation time.
    pub date: String,
    /// The files that hold what was said: one, or the microphone's and the system's side when untype kept them
    /// apart. The first is "the transcript".
    pub transcripts: Vec<String>,
    pub minutes: Option<String>,
    pub attachments: usize,
    /// What the calendar said of it: subject, start, end, organizer, as far as they were recorded.
    pub calendar: Option<Object>,
    /// The node whose folder holds the recording (moved there with `meeting move`); none while it is in untype's
    /// folder.
    pub held_by: Option<String>,
}

impl Meeting {
    pub fn transcript(&self) -> Option<&str> {
        self.transcripts.first().map(String::as_str)
    }

    pub fn subject(&self) -> Option<&str> {
        self.calendar.as_ref()?.get("subject")?.as_str()
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum LinkState {
    Ok,
    Missing,
    Ambiguous,
}

pub struct ResolvedLink {
    pub file: String,
    /// stem, folder (as it was when the link was made), title, date, note, added.
    pub link: Object,
    pub state: LinkState,
    pub meeting: Option<Meeting>,
    pub candidates: Vec<String>,
}

fn text<'a>(link: &'a Object, key: &str) -> &'a str {
    link.get(key).and_then(Value::as_str).unwrap_or("")
}

fn stem_of(files: &[String]) -> Option<String> {
    let mut counts: Vec<(String, usize)> = Vec::new();
    for file in files {
        let Some(suffix) = SUFFIXES.iter().find(|s| file.ends_with(**s) && file.len() > s.len()) else { continue };
        let stem = &file[..file.len() - suffix.len()];
        match counts.iter_mut().find(|(s, _)| s == stem) {
            Some((_, count)) => *count += 1,
            None => counts.push((stem.to_string(), 1)),
        }
    }
    let mut best: Option<(String, usize)> = None;
    for (stem, count) in counts {
        let better = match &best {
            None => true,
            Some((b, best_count)) => count > *best_count || (count == *best_count && utf16_len(&stem) < utf16_len(b)),
        };
        if better {
            best = Some((stem, count));
        }
    }
    best.map(|(stem, _)| stem)
}

fn stamp(text: &str) -> Option<String> {
    js_re!(r"([0-9]{4})-([0-9][0-9])-([0-9][0-9])-([0-9][0-9])-([0-9][0-9])").captures(text).map(|m| format!("{}-{}-{}T{}:{}", &m[1], &m[2], &m[3], &m[4], &m[5]))
}

/// JavaScript's idea of a value that counts as true.
fn truthy(value: &Value) -> bool {
    match value {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64().is_some_and(|n| n != 0.0),
        Value::String(s) => !s.is_empty(),
        _ => true,
    }
}

fn read_meeting(dir: &str) -> Result<Option<Meeting>> {
    let mut files = Vec::new();
    for entry in std::fs::read_dir(dir)? {
        let entry = entry?;
        if entry.file_type()?.is_file() {
            files.push(entry.file_name().to_string_lossy().into_owned());
        }
    }
    let Some(stem) = stem_of(&files) else { return Ok(None) };
    let folder = basename(dir).to_string();
    let named = js_re!(r"^(.+?)-recording-[0-9]{4}(?:-[0-9][0-9]){4}").captures(&folder).map(|m| m[1].to_string());
    let plain = js_re!(r"^recording-[0-9]{4}(?:-[0-9][0-9]){4}").is_match(&folder);
    let title = match named {
        Some(named) => Some(named),
        None if plain => None,
        None => Some(folder.clone()),
    };
    let date = match stamp(&folder).or_else(|| stamp(&stem)) {
        Some(date) => date,
        None => utf16_slice(&iso_of(std::fs::metadata(dir)?.created()?), 0, 16),
    };
    let first = |names: &[String]| names.iter().find(|n| files.contains(n)).map(|hit| join(dir, hit));
    let mut calendar = None;
    let studio = format!("{stem}.studio.json");
    if files.contains(&studio)
        && let Ok(read) = read_json(&join(dir, &studio))
            && let Some(meeting) = read.get("meeting").filter(|m| truthy(m)) {
                let mut kept = Object::new();
                for key in ["subject", "start", "end", "organizer"] {
                    if let Some(value) = meeting.get(key) {
                        kept.insert(key.to_string(), value.clone());
                    }
                }
                calendar = Some(kept);
            }
    let attachments_dir = join(dir, "attachments");
    // One text of the whole meeting when there is one; else the two sides untype wrote while recording.
    let whole = first(&[format!("{stem}.transcript.txt"), "transcript.md".to_string(), format!("{stem}.transcript.jsonl")]);
    let transcripts = match whole {
        Some(whole) => vec![whole],
        None => [format!("{stem}.microphone.transcript.jsonl"), format!("{stem}.system.transcript.jsonl")].iter().filter(|n| files.contains(n)).map(|n| join(dir, n)).collect(),
    };
    let attachments = if exists(&attachments_dir) {
        let mut count = 0;
        for entry in std::fs::read_dir(&attachments_dir)? {
            if !entry?.file_name().to_string_lossy().starts_with('.') {
                count += 1;
            }
        }
        count
    } else {
        0
    };
    Ok(Some(Meeting { minutes: first(&[format!("{stem}.minutes.md")]), folder, path: dir.to_string(), stem, title, date, transcripts, attachments, calendar, held_by: None }))
}

struct Said {
    at: String,
    line: String,
}

fn rows_of(path: &str) -> Result<Vec<Said>> {
    let side = if path.ends_with(".microphone.transcript.jsonl") {
        "me"
    } else if path.ends_with(".system.transcript.jsonl") {
        "others"
    } else {
        ""
    };
    let mut rows = Vec::new();
    for line in String::from_utf8_lossy(&std::fs::read(path)?).split('\n') {
        if js_trim(line).is_empty() {
            continue;
        }
        // A line that is not JSON is given as it is. One that is JSON but no object (null, a number) is given so
        // too when reading its fields fails upstream (null), else it has no text and is left out.
        let row = match serde_json::from_str::<Value>(line) {
            Ok(Value::Null) | Err(_) => {
                rows.push(Said { at: String::new(), line: line.to_string() });
                continue;
            }
            Ok(row) => row,
        };
        let Some(said) = row.get("text").and_then(Value::as_str).filter(|t| !js_trim(t).is_empty()) else { continue };
        let speaker = row.get("speaker").and_then(Value::as_str).unwrap_or("");
        let who = [side, speaker].iter().filter(|x| !x.is_empty()).copied().collect::<Vec<_>>().join(" ");
        let at = row.get("timestamp").and_then(Value::as_str).unwrap_or("").to_string();
        let line = format!("{}{}{}", if at.is_empty() { String::new() } else { format!("[{at}] ") }, if who.is_empty() { String::new() } else { format!("{who}: ") }, js_trim(said));
        rows.push(Said { at, line });
    }
    Ok(rows)
}

/// What was said in a meeting, as readable lines. A text transcript is given as it is; untype's JSONL rows become
/// "[time] speaker: text"; when the microphone ("me") and the system ("others") were kept apart, the two are put
/// together in the order of time.
///
/// Rows without a time keep their place, as upstream means them to: the rows that have a time are put in order
/// among themselves (rows of the same time stay as they came) and go back into the places the timed rows had.
/// Upstream gives this to JavaScript's sort with a comparison that is no order when a row has no time, so what
/// it answers for such a meeting depends on the engine's sort; this does not.
pub fn transcript_text(meeting: &Meeting) -> Result<Option<String>> {
    let Some(only) = meeting.transcripts.first() else { return Ok(None) };
    if meeting.transcripts.len() == 1 && !only.ends_with(".jsonl") {
        return Ok(Some(String::from_utf8_lossy(&std::fs::read(only)?).into_owned()));
    }
    let mut rows = Vec::new();
    for path in &meeting.transcripts {
        rows.extend(rows_of(path)?);
    }
    if meeting.transcripts.len() > 1 {
        let places: Vec<usize> = (0..rows.len()).filter(|i| !rows[*i].at.is_empty()).collect();
        let mut order = places.clone();
        order.sort_by(|a, b| compare(&rows[*a].at, &rows[*b].at));
        let lines: Vec<(String, String)> = order.iter().map(|i| (rows[*i].at.clone(), rows[*i].line.clone())).collect();
        for (place, (at, line)) in places.into_iter().zip(lines) {
            rows[place] = Said { at, line };
        }
    }
    Ok(Some(rows.into_iter().map(|r| r.line).collect::<Vec<_>>().join("\n")))
}

/// A folder of meeting folders as meetings.
fn meetings_in(parent: &str) -> Result<Vec<Meeting>> {
    let mut meetings = Vec::new();
    for name in list_dirs(parent)? {
        if name.starts_with('.') {
            continue;
        }
        if let Some(meeting) = read_meeting(&join(parent, &name))? {
            meetings.push(meeting);
        }
    }
    Ok(meetings)
}

fn newest_first(mut meetings: Vec<Meeting>) -> Vec<Meeting> {
    meetings.sort_by(|a, b| compare(&b.date, &a.date).then_with(|| compare(&a.folder, &b.folder)));
    meetings
}

/// Every meeting the tree can reach: those in untype's folder and those moved into a node
/// (`<node>/_meetings/<meeting folder>/`), which carry `held_by`. Newest first.
pub fn all_meetings<'a>(meetings_dir: &str, nodes: impl Iterator<Item = &'a TreeNode>) -> Result<Vec<Meeting>> {
    let mut all = meetings_in(meetings_dir)?;
    for node in nodes {
        let dir = join(&node.dir, MEETINGS_DIR);
        if exists(&dir) {
            all.extend(meetings_in(&dir)?.into_iter().map(|m| Meeting { held_by: Some(node.path.clone()), ..m }));
        }
    }
    Ok(newest_first(all))
}

/// A meeting from its folder name, its path, the stem of its files, or a part of its folder name.
pub fn find_meeting<'a>(meetings: &'a [Meeting], meetings_dir: &str, arg: &str) -> Result<&'a Meeting> {
    let text = js_trim(arg).trim_end_matches('/');
    let exact: Vec<&Meeting> = if is_absolute(text) { meetings.iter().filter(|m| resolve(&m.path) == resolve(text)).collect() } else { meetings.iter().filter(|m| norm(&m.folder) == norm(text)).collect() };
    if exact.len() == 1 {
        return Ok(exact[0]);
    }
    let pick = |found: Vec<&'a Meeting>, what: &str| -> Result<Option<&'a Meeting>> {
        match found.len() {
            0 => Ok(None),
            1 => Ok(Some(found[0])),
            _ => Err(Error::conflict(format!("{what} \"{arg}\" matches several meetings: {}.", found.iter().map(|m| m.folder.as_str()).collect::<Vec<_>>().join(", ")))),
        }
    };
    if let Some(found) = pick(meetings.iter().filter(|m| m.stem == text).collect(), "Stem")? {
        return Ok(found);
    }
    if let Some(found) = pick(meetings.iter().filter(|m| norm(&m.folder).contains(&norm(text))).collect(), "Name")? {
        return Ok(found);
    }
    Err(Error::not_found(format!("No meeting matches \"{arg}\" in {meetings_dir}.")))
}

fn link_files(node: &TreeNode) -> Result<Vec<String>> {
    let dir = join(&node.dir, MEETINGS_DIR);
    if !exists(&dir) {
        return Ok(Vec::new());
    }
    let mut names = Vec::new();
    for entry in std::fs::read_dir(&dir)? {
        let name = entry?.file_name().to_string_lossy().into_owned();
        if name.ends_with(".json") {
            names.push(name);
        }
    }
    // Upstream's plain `sort()`: by UTF-16 code units.
    names.sort_by(|a, b| a.encode_utf16().cmp(b.encode_utf16()));
    Ok(names.into_iter().map(|n| join(&dir, &n)).collect())
}

pub fn read_links(node: &TreeNode) -> Result<Vec<(String, Object)>> {
    link_files(node)?.into_iter().map(|file| read_object(&file).map(|link| (file, link))).collect()
}

pub fn count_links(node: &TreeNode) -> Result<usize> {
    Ok(link_files(node)?.len())
}

/// Where a linked meeting is now. The folder name as linked wins; otherwise the folder whose files carry the
/// same stem (untype renames only the folder when a meeting is named).
pub fn resolve_link(file: String, link: Object, meetings: &[Meeting]) -> ResolvedLink {
    let same_stem: Vec<&Meeting> = meetings.iter().filter(|m| link.get("stem").and_then(Value::as_str) == Some(m.stem.as_str())).collect();
    let same_name: Vec<&Meeting> = same_stem.iter().copied().filter(|m| link.get("folder").and_then(Value::as_str) == Some(m.folder.as_str())).collect();
    let chosen = if same_name.len() == 1 { same_name } else { same_stem };
    match chosen.len() {
        1 => ResolvedLink { file, link, state: LinkState::Ok, meeting: Some(chosen[0].clone()), candidates: Vec::new() },
        0 => ResolvedLink { file, link, state: LinkState::Missing, meeting: None, candidates: Vec::new() },
        _ => ResolvedLink { file, link, state: LinkState::Ambiguous, meeting: None, candidates: chosen.iter().map(|m| m.folder.clone()).collect() },
    }
}

pub fn resolved_links(node: &TreeNode, meetings: &[Meeting]) -> Result<Vec<ResolvedLink>> {
    Ok(read_links(node)?.into_iter().map(|(file, link)| resolve_link(file, link, meetings)).collect())
}

fn linked(node: &TreeNode, meeting: &Meeting, meetings: &[Meeting]) -> Result<bool> {
    Ok(resolved_links(node, meetings)?.iter().any(|r| r.meeting.as_ref().is_some_and(|m| m.path == meeting.path)))
}

pub fn link_meeting(cx: &Cx, node: &TreeNode, meeting: &Meeting, meetings: &[Meeting], note: Option<&str>) -> Result<Object> {
    if linked(node, meeting, meetings)? {
        return Err(Error::conflict(format!("\"{}\" is already linked to \"{}\".", meeting.folder, node.path)));
    }
    let dir = join(&node.dir, MEETINGS_DIR);
    std::fs::create_dir_all(&dir)?;
    let base = safe_name(&meeting.stem, 80);
    let mut file = join(&dir, &format!("{base}.json"));
    let mut n = 2;
    while exists(&file) {
        file = join(&dir, &format!("{base}~{n}.json"));
        n += 1;
    }
    let mut link = Object::new();
    link.insert("stem".into(), json!(meeting.stem));
    link.insert("folder".into(), json!(meeting.folder));
    link.insert("title".into(), json!(meeting.title));
    link.insert("date".into(), json!(meeting.date));
    link.insert("added".into(), json!(cx.now()));
    if let Some(note) = note {
        link.insert("note".into(), json!(note));
    }
    write_json(&file, &link)?;
    Ok(link)
}

/// Removes the link; the meeting itself is never touched. Works for links whose meeting is gone, too.
pub fn unlink_meeting(node: &TreeNode, meetings: &[Meeting], arg: &str) -> Result<Object> {
    let wanted = norm(arg.trim_end_matches('/'));
    let links = resolved_links(node, meetings)?;
    let of = |r: &ResolvedLink, what: fn(&Meeting) -> &str| norm(r.meeting.as_ref().map(what).unwrap_or(""));
    let tries: [Vec<&ResolvedLink>; 3] = [
        links.iter().filter(|r| norm(text(&r.link, "folder")) == wanted || of(r, |m| &m.folder) == wanted || of(r, |m| &m.path) == wanted).collect(),
        links.iter().filter(|r| norm(text(&r.link, "stem")) == wanted).collect(),
        links.iter().filter(|r| norm(text(&r.link, "folder")).contains(&wanted) || of(r, |m| &m.folder).contains(&wanted)).collect(),
    ];
    let Some(found) = tries.iter().find(|t| !t.is_empty()) else {
        return Err(Error::not_found(format!("\"{}\" has no linked meeting matching \"{arg}\".", node.path)));
    };
    if found.len() > 1 {
        return Err(Error::conflict(format!("\"{arg}\" matches several linked meetings: {}.", found.iter().map(|r| text(&r.link, "folder")).collect::<Vec<_>>().join(", "))));
    }
    let hit = found[0];
    if let Some(meeting) = hit.meeting.as_ref().filter(|m| m.held_by.as_deref() == Some(node.path.as_str())) {
        return Err(Error::conflict(format!(
            "The recording of \"{}\" is in \"{}\". Move it back first (meeting move --back): removing the link would leave it there unlisted.",
            meeting.folder, node.path
        )));
    }
    std::fs::remove_file(&hit.file)?;
    Ok(hit.link.clone())
}

pub fn link_view(r: &ResolvedLink) -> Object {
    let m = r.meeting.as_ref();
    let or_link = |now: Option<Value>, key: &str| now.unwrap_or_else(|| r.link.get(key).cloned().unwrap_or(Value::Null));
    let mut out = Object::new();
    out.insert("state".into(), json!(match r.state {
        LinkState::Ok => "ok",
        LinkState::Missing => "missing",
        LinkState::Ambiguous => "ambiguous",
    }));
    out.insert("title".into(), or_link(m.and_then(|m| m.title.clone()).map(Value::String), "title"));
    out.insert("date".into(), or_link(m.map(|m| json!(m.date)), "date"));
    out.insert("folder".into(), or_link(m.map(|m| json!(m.folder)), "folder"));
    out.insert("path".into(), json!(m.map(|m| &m.path)));
    out.insert("transcript".into(), json!(m.and_then(Meeting::transcript)));
    out.insert("transcripts".into(), json!(m.map(|m| m.transcripts.clone()).unwrap_or_default()));
    out.insert("heldBy".into(), json!(m.and_then(|m| m.held_by.as_ref())));
    out.insert("minutes".into(), json!(m.and_then(|m| m.minutes.as_ref())));
    out.insert("attachments".into(), json!(m.map(|m| m.attachments)));
    out.insert("calendar".into(), json!(m.and_then(|m| m.calendar.as_ref())));
    out.insert("stem".into(), r.link.get("stem").cloned().unwrap_or(Value::Null));
    out.insert("note".into(), r.link.get("note").cloned().unwrap_or(Value::Null));
    out.insert("linked".into(), r.link.get("added").cloned().unwrap_or(Value::Null));
    if r.state == LinkState::Ambiguous {
        out.insert("candidates".into(), json!(r.candidates));
    }
    out
}

/// Every file and folder under a folder with its size ("dir" for a folder), in one line: what a copy must equal.
fn sizes(dir: &str) -> Result<String> {
    fn walk(dir: &str, under: &str, out: &mut Vec<String>) -> Result<()> {
        for entry in std::fs::read_dir(dir)? {
            let name = entry?.file_name().to_string_lossy().into_owned();
            let path = join(dir, &name);
            let inside = if under.is_empty() { name } else { join(under, &name) };
            let meta = std::fs::metadata(&path)?;
            out.push(format!("{inside}:{}", if meta.is_file() { meta.len().to_string() } else { "dir".to_string() }));
            if std::fs::symlink_metadata(&path)?.is_dir() {
                walk(&path, &inside, out)?;
            }
        }
        Ok(())
    }
    let mut out = Vec::new();
    walk(dir, "", &mut out)?;
    out.sort();
    Ok(out.join("|"))
}

/// A folder copied with what is in it, the times of its files kept; nothing that is there is replaced.
fn copy_folder(from: &str, to: &str) -> Result<()> {
    std::fs::create_dir(to)?;
    for entry in std::fs::read_dir(from)? {
        let entry = entry?;
        let name = entry.file_name().to_string_lossy().into_owned();
        let (source, target) = (join(from, &name), join(to, &name));
        if entry.file_type()?.is_dir() {
            copy_folder(&source, &target)?;
        } else {
            let meta = std::fs::metadata(&source)?;
            let mut read = std::fs::File::open(&source)?;
            let mut written = std::fs::OpenOptions::new().write(true).create_new(true).open(&target)?;
            std::io::copy(&mut read, &mut written)?;
            let mut times = std::fs::FileTimes::new();
            if let Ok(modified) = meta.modified() {
                times = times.set_modified(modified);
            }
            if let Ok(accessed) = meta.accessed() {
                times = times.set_accessed(accessed);
            }
            written.set_times(times)?;
        }
    }
    Ok(())
}

/// Moves a folder; across disks it is copied, checked, and the original put in `trash_root`'s `.trash`.
fn move_folder(cx: &Cx, from: &str, to: &str, trash_root: &str) -> Result<Option<String>> {
    match std::fs::rename(from, to) {
        Ok(()) => return Ok(None),
        Err(error) if error.kind() == std::io::ErrorKind::CrossesDevices => {}
        Err(error) => return Err(error.into()),
    }
    copy_folder(from, to)?;
    if sizes(from)? != sizes(to)? {
        return Err(Error::conflict(format!("The copy of \"{from}\" to \"{to}\" is not complete; the original is untouched. Remove the copy and try again.")));
    }
    to_trash(cx, trash_root, from).map(Some)
}

/// Moves a recording's folder from untype's folder into the node (`<node>/_meetings/<folder>/`), linking it when
/// it is not linked yet. Asked for by the user (upstream's P-050): the one command that moves a meeting folder.
pub fn move_meeting_in(cx: &Cx, node: &TreeNode, meeting: &Meeting, meetings: &[Meeting], meetings_dir: &str, note: Option<&str>) -> Result<Object> {
    if let Some(holder) = &meeting.held_by {
        return Err(Error::conflict(format!("\"{}\" is already in \"{holder}\".", meeting.folder)));
    }
    let target = join_all(&node.dir, &[MEETINGS_DIR, &meeting.folder]);
    if exists(&target) {
        return Err(Error::conflict(format!("\"{}\" already holds a folder \"{}\".", node.path, meeting.folder)));
    }
    let was_linked = linked(node, meeting, meetings)?;
    if !was_linked {
        link_meeting(cx, node, meeting, meetings, note)?;
    }
    std::fs::create_dir_all(join(&node.dir, MEETINGS_DIR))?;
    let trashed = move_folder(cx, &meeting.path, &target, meetings_dir)?;
    let mut out = Object::new();
    out.insert("node".into(), json!(node.path));
    out.insert("meeting".into(), json!(meeting.folder));
    out.insert("from".into(), json!(meeting.path));
    out.insert("to".into(), json!(target));
    out.insert("linked".into(), json!(!was_linked));
    if let Some(trashed) = trashed {
        out.insert("originalIn".into(), json!(trashed));
    }
    Ok(out)
}

/// Puts a recording that a node holds back into untype's folder. The link stays.
pub fn move_meeting_back(cx: &Cx, node: &TreeNode, meeting: &Meeting, meetings_dir: &str, trash_root: &str) -> Result<Object> {
    if meeting.held_by.as_deref() != Some(node.path.as_str()) {
        let where_ = match &meeting.held_by {
            Some(holder) if !holder.is_empty() => format!(": it is in \"{holder}\""),
            _ => ": it is in the meetings folder".to_string(),
        };
        return Err(Error::conflict(format!("\"{}\" is not in \"{}\"{where_}.", meeting.folder, node.path)));
    }
    let target = join(meetings_dir, &meeting.folder);
    if exists(&target) {
        return Err(Error::conflict(format!("The meetings folder already has \"{}\".", meeting.folder)));
    }
    let trashed = move_folder(cx, &meeting.path, &target, trash_root)?;
    let mut out = Object::new();
    out.insert("node".into(), json!(node.path));
    out.insert("meeting".into(), json!(meeting.folder));
    out.insert("from".into(), json!(meeting.path));
    out.insert("to".into(), json!(target));
    if let Some(trashed) = trashed {
        out.insert("originalIn".into(), json!(trashed));
    }
    Ok(out)
}

/// Opens a recording's folder in untype studio (`command <folder>`: the app, on that recording alone) and leaves
/// it running. What the app says goes to `log_file`; when it ends at once with a failure, that is the error.
pub fn open_in_studio(programs: &dyn Programs, command: &str, meeting: &Meeting, log_file: &str) -> Result<Value> {
    if !is_absolute(command) || !exists(command) {
        return Err(Error::config(format!("{} points to {command}, which is not there. It is the untype-studio executable (an absolute path).", crate::brand::env("STUDIO_COMMAND"))));
    }
    let failed = |said: String| Error::new("studio", format!("untype studio did not open \"{}\": {said}", meeting.folder));
    match programs.start(command, std::slice::from_ref(&meeting.path), log_file, 1500) {
        None | Some(Ok(0)) => Ok(json!({ "opened": meeting.folder, "path": meeting.path, "with": command })),
        Some(Err(said)) => Err(failed(said)),
        Some(Ok(code)) => {
            let log = String::from_utf8_lossy(&std::fs::read(log_file)?).into_owned();
            let said = js_trim(&log).split('\n').take(3).collect::<Vec<_>>().join(" ");
            Err(failed(if said.is_empty() { format!("it ended with status {code}") } else { said }))
        }
    }
}
