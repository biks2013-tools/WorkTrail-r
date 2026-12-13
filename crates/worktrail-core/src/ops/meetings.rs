//! The commands of meetings, the search and the check: `meeting …`, `search`, `check`. Ports of their handlers
//! in src/main.ts.

use super::Context;
use crate::errors::{Error, Result};
use crate::meetings::{self, Meeting};
use crate::paths::join;
use crate::store::{NodeIx, Tree, TreeNode, load_tree, node_summary, resolve_node, resolve_parent, subtree, trash_home};
use crate::text::{js_re, js_trim, nfc, utf16_slice};
use crate::{brand, search};
use serde_json::{Value, json};

struct Open {
    tree: Tree,
    dir: String,
    meetings: Vec<Meeting>,
}

fn open(cx: &Context) -> Result<Open> {
    let tree = load_tree(&cx.config.root()?)?;
    let dir = cx.config.meetings_dir()?;
    let meetings = meetings::all_meetings(&dir, tree.all.iter())?;
    Ok(Open { tree, dir, meetings })
}

/// The meetings linked to a node that are found.
fn linked(node: &TreeNode, meetings: &[Meeting]) -> Result<Vec<Meeting>> {
    Ok(meetings::resolved_links(node, meetings)?.into_iter().filter_map(|r| r.meeting).collect())
}

pub fn available(cx: &Context, since: Option<&str>, unlinked: bool, matching: Option<&str>) -> Result<Value> {
    let o = open(cx)?;
    if since.is_some_and(|s| !js_re!(r"^[0-9]{4}-[0-9][0-9]-[0-9][0-9]$").is_match(s)) {
        return Err(Error::usage("--since must be yyyy-MM-dd."));
    }
    let matching = matching.map(|m| nfc(m).to_lowercase());
    let mut linked_in: Vec<(String, Vec<String>)> = Vec::new();
    for node in &o.tree.all {
        for r in meetings::resolved_links(node, &o.meetings)? {
            if let Some(m) = r.meeting {
                match linked_in.iter_mut().find(|(path, _)| *path == m.path) {
                    Some((_, nodes)) => nodes.push(node.path.clone()),
                    None => linked_in.push((m.path, vec![node.path.clone()])),
                }
            }
        }
    }
    let nodes_of = |m: &Meeting| linked_in.iter().find(|(path, _)| *path == m.path).map(|(_, nodes)| nodes.clone());
    let rows: Vec<Value> = o
        .meetings
        .iter()
        .filter(|m| since.is_none_or(|s| utf16_slice(&m.date, 0, 10).as_str() >= s))
        .filter(|m| matching.as_ref().is_none_or(|wanted| nfc(&format!("{} {}", m.folder, m.subject().unwrap_or(""))).to_lowercase().contains(wanted)))
        .filter(|m| !unlinked || nodes_of(m).is_none())
        .map(|m| json!({ "date": m.date, "title": m.title, "folder": m.folder, "calendar": m.subject(), "hasMinutes": m.minutes.is_some(), "linkedIn": nodes_of(m).unwrap_or_default(), "heldBy": m.held_by }))
        .collect();
    Ok(Value::Array(rows))
}

pub fn link(cx: &Context, at: &str, meeting: &str, note: Option<&str>, move_in: bool) -> Result<Value> {
    let o = open(cx)?;
    let node = o.tree.node(resolve_node(&o.tree, at)?);
    let found = meetings::find_meeting(&o.meetings, &o.dir, meeting)?;
    let moved = if move_in { Some(meetings::move_meeting_in(&cx.cx(), node, found, &o.meetings, &o.dir, note)?) } else { None };
    if moved.is_none() {
        meetings::link_meeting(&cx.cx(), node, found, &o.meetings, note)?;
    }
    let after;
    let now = match &moved {
        Some(moved) => {
            after = meetings::all_meetings(&o.dir, o.tree.all.iter())?;
            meetings::find_meeting(&after, &o.dir, moved.get("to").and_then(Value::as_str).unwrap_or(""))?
        }
        None => found,
    };
    let mut out = json!({ "node": node.path, "meeting": { "title": now.title, "date": now.date, "folder": now.folder, "path": now.path, "transcript": now.transcript(), "minutes": now.minutes } });
    if let (Some(moved), Some(out)) = (moved, out.as_object_mut()) {
        out.insert("moved".into(), Value::Object(moved));
    }
    Ok(out)
}

pub fn move_(cx: &Context, at: &str, meeting: &str, back: bool) -> Result<Value> {
    let o = open(cx)?;
    let ix = resolve_node(&o.tree, at)?;
    let node = o.tree.node(ix);
    let found = meetings::find_meeting(&o.meetings, &o.dir, meeting)?;
    Ok(Value::Object(if back { meetings::move_meeting_back(&cx.cx(), node, found, &o.dir, &trash_home(&o.tree, ix))? } else { meetings::move_meeting_in(&cx.cx(), node, found, &o.meetings, &o.dir, None)? }))
}

pub fn transcript(cx: &Context, at: &str, meeting: &str) -> Result<Value> {
    let o = open(cx)?;
    let node = o.tree.node(resolve_node(&o.tree, at)?);
    let of_node = linked(node, &o.meetings)?;
    let found = meetings::find_meeting(&of_node, &o.dir, meeting)?;
    let Some(text) = meetings::transcript_text(found)? else {
        return Err(Error::not_found(format!("\"{}\" has no transcript.", found.folder)));
    };
    Ok(json!({ "node": node.path, "folder": found.folder, "files": found.transcripts, "text": text }))
}

pub fn open_(cx: &Context, at: &str, meeting: &str) -> Result<Value> {
    let o = open(cx)?;
    let node = o.tree.node(resolve_node(&o.tree, at)?);
    let of_node = linked(node, &o.meetings)?;
    let found = meetings::find_meeting(&of_node, &o.dir, meeting)?;
    let command = cx.config.need(&brand::env("STUDIO_COMMAND"), "the untype-studio executable, e.g. ~/.local/bin/untype-studio")?;
    meetings::open_in_studio(cx.programs, &command, found, &join(&cx.config.tool_dir, "studio.log"))
}

pub fn unlink(cx: &Context, at: &str, meeting: &str) -> Result<Value> {
    let o = open(cx)?;
    let node = o.tree.node(resolve_node(&o.tree, at)?);
    let link = meetings::unlink_meeting(node, &o.meetings, meeting)?;
    Ok(json!({ "node": node.path, "unlinked": link.get("folder") }))
}

pub fn list(cx: &Context, at: &str, recursive: bool) -> Result<Value> {
    let tree = load_tree(&cx.config.root()?)?;
    let nodes: Vec<NodeIx> = match resolve_parent(&tree, at)? {
        Some(start) if recursive => subtree(&tree, start),
        Some(start) => vec![start],
        None if recursive => (0..tree.all.len()).collect(),
        None => Vec::new(),
    };
    let all = meetings::all_meetings(&cx.config.meetings_dir()?, tree.all.iter())?;
    let mut rows = Vec::new();
    for ix in nodes {
        let node = tree.node(ix);
        for r in meetings::resolved_links(node, &all)? {
            let mut row = worktrail_contract::Object::new();
            row.insert("node".into(), json!(node.path));
            row.extend(meetings::link_view(&r));
            rows.push(Value::Object(row));
        }
    }
    Ok(Value::Array(rows))
}

pub fn where_(cx: &Context, meeting: &str) -> Result<Value> {
    let o = open(cx)?;
    let found = meetings::find_meeting(&o.meetings, &o.dir, meeting)?;
    let mut nodes = Vec::new();
    for node in &o.tree.all {
        if linked(node, &o.meetings)?.iter().any(|m| m.path == found.path) {
            nodes.push(serde_json::to_value(node_summary(node)).map_err(|e| Error::internal(e.to_string()))?);
        }
    }
    Ok(json!({ "meeting": { "title": found.title, "date": found.date, "folder": found.folder, "path": found.path }, "nodes": nodes }))
}

pub fn search(cx: &Context, text: &str, within: Option<&str>, transcripts: bool) -> Result<Value> {
    let tree = load_tree(&cx.config.root()?)?;
    let start = match within {
        None => None,
        Some(at) => resolve_parent(&tree, at)?,
    };
    let all = if transcripts { Some(meetings::all_meetings(&cx.config.meetings_dir()?, tree.all.iter())?) } else { None };
    if js_trim(text).is_empty() {
        return Err(Error::usage("The search text is empty."));
    }
    let nodes: Vec<&TreeNode> = match start {
        Some(start) => subtree(&tree, start).into_iter().map(|ix| tree.node(ix)).collect(),
        None => tree.all.iter().collect(),
    };
    Ok(Value::Array(search::search(&nodes, text, all.as_deref(), transcripts)?))
}

pub fn check(cx: &Context) -> Result<Value> {
    let tree = load_tree(&cx.config.root()?)?;
    let all = meetings::all_meetings(&cx.config.meetings_dir()?, tree.all.iter())?;
    Ok(json!({ "nodes": tree.all.len(), "problems": search::check(&tree, &all)? }))
}
