//! Port of src/prompts.ts: the user's prompts for the assistant, texts with a name and a title that the app
//! offers as ready starts. They are kept at three levels, and a node gets those of every level above it:
//!
//!  - the application: `prompts.json` in the tool's folder, for every node and for the whole tree;
//!  - a project collection (a top-level node) and any node under it: `prompts` in its node.json, for the node
//!    and everything under it.
//!
//! The name is what a prompt is known by: a prompt lower down with the name of one above replaces it there, and
//! a level can switch off (`promptsOff`) a prompt that comes from above. The starts the app always had are the
//! built-in level, above the application's. Lists report every prompt with its flags and never leave one out.

use crate::errors::{Error, Result};
use crate::json::{read_json, write_json};
use crate::paths::{exists, join};
use crate::store::{Cx, NodeIx, Tree, save_node};
use crate::text::{js_trim, nfc, norm, utf16_len};
use serde_json::{Value, json};
use worktrail_contract::Object;

const PLACES: [&str; 2] = ["collection", "project"];
const FILE: &str = "prompts.json";
const MAX_NAME: usize = 40;
const MAX_TITLE: usize = 80;
const MAX_TEXT: usize = 20000;

/// The starts the app offered before there were prompts of the user's: for the whole tree, or for a node.
const BUILT_IN: [(&str, &str, &str); 5] = [
    ("no-activity", "Which cases have had no activity lately?", "tree"),
    ("organise-tree", "Suggest a better organisation of the tree.", "tree"),
    ("evaluate", "Evaluate where this case stands and write it up as a document.", "node"),
    ("open-items", "What is still open here, and who owes what?", "node"),
    ("organise-node", "Suggest a better organisation of what is inside this node.", "node"),
];

/// `--show`: "collection", "project", "collection,project" (or "both"), or "none".
pub fn places(value: &str) -> Result<Vec<String>> {
    let words: Vec<String> = value.split(',').map(|w| js_trim(w).to_lowercase()).filter(|w| !w.is_empty()).collect();
    if words.len() == 1 && words[0] == "both" {
        return Ok(PLACES.iter().map(|p| p.to_string()).collect());
    }
    if words.len() == 1 && words[0] == "none" {
        return Ok(Vec::new());
    }
    let wrong = words.iter().find(|w| !PLACES.contains(&w.as_str()));
    if words.is_empty() || wrong.is_some() {
        return Err(Error::usage(format!("--show takes collection, project, both or none{}.", wrong.map(|w| format!(", not \"{w}\"")).unwrap_or_default())));
    }
    Ok(PLACES.iter().filter(|p| words.iter().any(|w| w == *p)).map(|p| p.to_string()).collect())
}

/// Where prompts are kept: the application (the tool's folder), or a node.
pub struct Level<'a> {
    pub tool_dir: &'a str,
    pub node: Option<NodeIx>,
}

fn text_of(prompt: &Value, key: &str) -> String {
    prompt.get(key).and_then(Value::as_str).unwrap_or("").to_string()
}

fn list_of(value: Option<&Value>) -> Vec<Value> {
    match value {
        Some(Value::Array(items)) => items.clone(),
        _ => Vec::new(),
    }
}

fn strings(value: Option<&Value>) -> Vec<String> {
    list_of(value).iter().filter_map(|v| v.as_str().map(str::to_string)).collect()
}

fn read_app(tool_dir: &str) -> Result<Value> {
    let path = join(tool_dir, FILE);
    if exists(&path) { read_json(&path) } else { Ok(json!({})) }
}

fn own(tree: &Tree, tool_dir: &str, node: Option<NodeIx>) -> Result<Vec<Value>> {
    Ok(match node {
        Some(ix) => list_of(tree.node(ix).data.0.get("prompts")),
        None => list_of(read_app(tool_dir)?.get("prompts")),
    })
}

fn off(tree: &Tree, tool_dir: &str, node: Option<NodeIx>) -> Result<Vec<String>> {
    Ok(match node {
        Some(ix) => strings(tree.node(ix).data.0.get("promptsOff")),
        None => strings(read_app(tool_dir)?.get("off")),
    })
}

fn save(cx: &Cx, tree: &mut Tree, level: &Level, prompts: Vec<Value>, switched_off: Vec<String>) -> Result<()> {
    match level.node {
        Some(ix) => {
            let node = &mut tree.all[ix];
            if prompts.is_empty() { node.data.delete("prompts") } else { node.data.set("prompts", Value::Array(prompts)) }
            if switched_off.is_empty() { node.data.delete("promptsOff") } else { node.data.set("promptsOff", json!(switched_off)) }
            save_node(cx, node)
        }
        None => write_json(&join(level.tool_dir, FILE), &json!({ "prompts": prompts, "off": switched_off })),
    }
}

/// "collection" for a top-level node, "project" for any node under one.
fn level_of(tree: &Tree, node: Option<NodeIx>) -> &'static str {
    match node {
        None => "app",
        Some(ix) if tree.node(ix).parent.is_none() => "collection",
        Some(_) => "project",
    }
}

fn place(tree: &Tree, level: &Level) -> String {
    match level.node {
        Some(ix) => format!("\"{}\"", tree.node(ix).path),
        None => "The application".to_string(),
    }
}

/// What is kept for `show`: nothing when it is both (the usual case), and never at a project.
fn kept(tree: &Tree, level: &Level, show: Option<&[String]>) -> Result<Option<Vec<String>>> {
    let Some(show) = show else { return Ok(None) };
    if let Some(ix) = level.node.filter(|ix| tree.node(*ix).parent.is_some()) {
        return Err(Error::usage(format!(
            "\"{}\" is a project: its prompts are shown there only, so --show does not apply. It is for a prompt of the application or of a project collection.",
            tree.node(ix).path
        )));
    }
    Ok(if show.len() == PLACES.len() { None } else { Some(show.to_vec()) })
}

fn clean_name(name: &str) -> Result<String> {
    let whole = nfc(name);
    let clean = js_trim(&whole);
    if clean.is_empty() {
        return Err(Error::usage("A prompt needs a name."));
    }
    if utf16_len(clean) > MAX_NAME {
        return Err(Error::usage(format!("A prompt's name can have up to {MAX_NAME} characters.")));
    }
    if clean.chars().any(|c| crate::text::is_js_space(c) || c == '/') {
        return Err(Error::usage("A prompt's name is one word: no spaces and no \"/\" (use - or _)."));
    }
    Ok(clean.to_string())
}

fn clean_title(title: &str) -> Result<String> {
    let clean = js_trim(title);
    if clean.is_empty() {
        return Err(Error::usage("A prompt needs a title."));
    }
    if utf16_len(clean) > MAX_TITLE {
        return Err(Error::usage(format!("A prompt's title can have up to {MAX_TITLE} characters.")));
    }
    if clean.contains(['\r', '\n']) {
        return Err(Error::usage("A prompt's title is one line."));
    }
    Ok(clean.to_string())
}

fn clean_text(text: &str) -> Result<String> {
    let clean = js_trim(text);
    if clean.is_empty() {
        return Err(Error::usage("A prompt needs its text."));
    }
    if utf16_len(clean) > MAX_TEXT {
        return Err(Error::usage(format!("A prompt's text can have up to {MAX_TEXT} characters.")));
    }
    Ok(clean.to_string())
}

fn prompt(name: String, title: String, text: String, show: Option<Vec<String>>) -> Value {
    let mut out = Object::new();
    out.insert("name".into(), json!(name));
    out.insert("title".into(), json!(title));
    out.insert("text".into(), json!(text));
    if let Some(show) = show {
        out.insert("show".into(), json!(show));
    }
    Value::Object(out)
}

/// The place of the level's own prompt of that name.
fn find(tree: &Tree, level: &Level, name: &str) -> Result<usize> {
    let all = own(tree, level.tool_dir, level.node)?;
    all.iter().position(|p| norm(&text_of(p, "name")) == norm(name)).ok_or_else(|| {
        let has = if all.is_empty() { String::new() } else { format!(" It has: {}.", all.iter().map(|p| text_of(p, "name")).collect::<Vec<_>>().join(", ")) };
        Error::not_found(format!("{} has no prompt \"{}\" of its own.{has}", place(tree, level), js_trim(name)))
    })
}

/// A prompt as a list reports it.
struct Listed {
    name: String,
    title: String,
    text: String,
    level: &'static str,
    node: Option<NodeIx>,
    for_: Option<&'static str>,
    own: bool,
    off: bool,
    off_at: Option<String>,
    replaced: bool,
    show: Option<Vec<String>>,
    shown: bool,
}

fn listed(tree: &Tree, level: &Level) -> Result<Vec<Listed>> {
    let mut chain: Vec<Option<NodeIx>> = vec![None];
    let mut up = Vec::new();
    let mut at = level.node;
    while let Some(ix) = at {
        up.insert(0, Some(ix));
        at = tree.node(ix).parent;
    }
    chain.extend(up);
    let mut out: Vec<Listed> = BUILT_IN
        .iter()
        .map(|(name, text, for_)| Listed { name: name.to_string(), title: text.to_string(), text: text.to_string(), level: "builtin", node: None, for_: Some(for_), own: false, off: false, off_at: None, replaced: false, show: None, shown: true })
        .collect();
    // The kind of list asked about: a project collection's, a project's, or (none) the application's own.
    let asked = level.node.map(|ix| if tree.node(ix).parent.is_none() { "collection" } else { "project" });
    for node in chain {
        let names: Vec<String> = off(tree, level.tool_dir, node)?.iter().map(|n| norm(n)).collect();
        for p in &mut out {
            if p.shown && !p.off && !p.replaced && names.contains(&norm(&p.name)) {
                p.off = true;
                p.off_at = Some(node.map(|ix| tree.node(ix).path.clone()).unwrap_or_else(|| "app".to_string()));
            }
        }
        // The application's prompts and a collection's say where they are shown; a project's are shown at it and below.
        let chooses = node.is_none_or(|ix| tree.node(ix).parent.is_none());
        for p in own(tree, level.tool_dir, node)? {
            let show = chooses.then(|| match p.get("show") {
                None | Some(Value::Null) => PLACES.iter().map(|s| s.to_string()).collect(),
                other => strings(other),
            });
            let shown = match (&asked, &show) {
                (Some(asked), Some(show)) => show.iter().any(|s| s == asked),
                _ => true,
            };
            let name = text_of(&p, "name");
            if shown {
                for above in &mut out {
                    if norm(&above.name) == norm(&name) {
                        above.replaced = true;
                    }
                }
            }
            out.push(Listed { name, title: text_of(&p, "title"), text: text_of(&p, "text"), level: level_of(tree, node), node, for_: None, own: node == level.node, off: false, off_at: None, replaced: false, show, shown });
        }
    }
    Ok(out)
}

/// Every prompt that reaches the level, from the built-in ones down to its own, in that order; the ones in use
/// are those `shown` and neither `off` nor `replaced`. A prompt that is not shown here (its level keeps it out
/// of this kind of list) replaces nothing and is not switched here.
pub fn list_prompts(tree: &Tree, level: &Level) -> Result<Value> {
    let rows: Vec<Value> = listed(tree, level)?
        .into_iter()
        .map(|p| {
            let node = p.node.map(|ix| tree.node(ix));
            json!({
                "name": p.name, "title": p.title, "text": p.text, "level": p.level,
                "node": node.map(|n| n.data.id()), "nodeTitle": node.map(|n| n.data.title()), "nodePath": node.map(|n| n.path.as_str()),
                "for": p.for_, "own": p.own, "off": p.off, "offAt": p.off_at, "replaced": p.replaced, "show": p.show, "shown": p.shown,
            })
        })
        .collect();
    let node = level.node.map(|ix| tree.node(ix));
    Ok(json!({
        "level": level_of(tree, level.node),
        "node": node.map(|n| n.data.id()),
        "path": node.map(|n| n.path.as_str()),
        "title": node.map(|n| n.data.title()),
        "prompts": rows,
        "off": off(tree, level.tool_dir, level.node)?,
    }))
}

pub fn add_prompt(cx: &Cx, tree: &mut Tree, level: &Level, name: &str, title: &str, text: &str, show: Option<&[String]>) -> Result<Value> {
    let (name, title, text) = (clean_name(name)?, clean_title(title)?, clean_text(text)?);
    let show = kept(tree, level, show)?;
    let mut all = own(tree, level.tool_dir, level.node)?;
    if all.iter().any(|p| norm(&text_of(p, "name")) == norm(&name)) {
        return Err(Error::conflict(format!("{} already has a prompt \"{name}\".", place(tree, level))));
    }
    all.push(prompt(name, title, text, show));
    let switched = off(tree, level.tool_dir, level.node)?;
    save(cx, tree, level, all, switched)?;
    list_prompts(tree, level)
}

/// What `prompt update` may change; a field that is none stays.
#[derive(Default)]
pub struct Changes<'a> {
    pub name: Option<&'a str>,
    pub title: Option<&'a str>,
    pub text: Option<&'a str>,
    pub show: Option<&'a [String]>,
}

pub fn update_prompt(cx: &Cx, tree: &mut Tree, level: &Level, name: &str, changes: &Changes) -> Result<Value> {
    let at = find(tree, level, name)?;
    if changes.name.is_none() && changes.title.is_none() && changes.text.is_none() && changes.show.is_none() {
        return Err(Error::usage("Nothing to change: give --name, --title, --body or --show."));
    }
    let mut all = own(tree, level.tool_dir, level.node)?;
    let old = all[at].clone();
    let next_name = match changes.name {
        None => text_of(&old, "name"),
        Some(name) => clean_name(name)?,
    };
    let title = match changes.title {
        None => text_of(&old, "title"),
        Some(title) => clean_title(title)?,
    };
    let text = match changes.text {
        None => text_of(&old, "text"),
        Some(text) => clean_text(text)?,
    };
    let show = match changes.show {
        None => old.get("show").filter(|s| !s.is_null()).map(|s| strings(Some(s))),
        some => kept(tree, level, some)?,
    };
    if all.iter().enumerate().any(|(i, p)| i != at && norm(&text_of(p, "name")) == norm(&next_name)) {
        return Err(Error::conflict(format!("{} already has a prompt \"{next_name}\".", place(tree, level))));
    }
    all[at] = prompt(next_name, title, text, show);
    let switched = off(tree, level.tool_dir, level.node)?;
    save(cx, tree, level, all, switched)?;
    list_prompts(tree, level)
}

pub fn remove_prompt(cx: &Cx, tree: &mut Tree, level: &Level, name: &str) -> Result<Value> {
    let at = find(tree, level, name)?;
    let mut all = own(tree, level.tool_dir, level.node)?;
    all.remove(at);
    let switched = off(tree, level.tool_dir, level.node)?;
    save(cx, tree, level, all, switched)?;
    list_prompts(tree, level)
}

/// Switches a prompt that comes from above off at this level (for it and what is under it), or on again. A
/// prompt of the level itself is not switched: it is changed or removed.
pub fn switch_prompt(cx: &Cx, tree: &mut Tree, level: &Level, name: &str, on: bool) -> Result<Value> {
    let found: Vec<Listed> = listed(tree, level)?.into_iter().filter(|p| p.shown && norm(&p.name) == norm(name)).collect();
    let mine = off(tree, level.tool_dir, level.node)?;
    let has = mine.iter().any(|n| norm(n) == norm(name));
    if found.is_empty() && !(on && has) {
        let whom = match level.node {
            Some(ix) => format!("\"{}\"", tree.node(ix).path),
            None => "the application".to_string(),
        };
        return Err(Error::not_found(format!("No prompt \"{}\" reaches {whom}.", js_trim(name))));
    }
    let all = own(tree, level.tool_dir, level.node)?;
    if on {
        if !has {
            if let Some(above) = found.iter().find(|p| p.off) {
                let at = match above.off_at.as_deref() {
                    Some("app") => "the application's level".to_string(),
                    other => format!("\"{}\"", other.unwrap_or("null")),
                };
                return Err(Error::conflict(format!("\"{}\" is switched off at {at}, not here: switch it on there.", above.name)));
            }
            return Err(Error::conflict(format!("\"{}\" is not switched off here.", js_trim(name))));
        }
        save(cx, tree, level, all, mine.into_iter().filter(|n| norm(n) != norm(name)).collect())?;
    } else {
        let Some(above) = found.iter().find(|p| !p.own) else {
            return Err(Error::conflict(format!("\"{}\" is a prompt of this level: change it or remove it (prompt update, prompt remove).", found[0].name)));
        };
        if !has {
            let mut next = mine;
            next.push(above.name.clone());
            save(cx, tree, level, all, next)?;
        }
    }
    list_prompts(tree, level)
}
