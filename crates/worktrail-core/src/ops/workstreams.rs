//! The commands of workstreams and of the story of a node. Ports of their handlers in src/main.ts.

use super::Context;
use crate::errors::{Error, Result};
use crate::meetings;
use crate::page_pictures::{Studio, page_list};
use crate::paths::{dirname, exists, resolve};
use crate::store::{NodeIx, Tree, TreeNode, load_tree, resolve_node, save_node, trash_home};
use crate::text::js_re;
use crate::workstreams::{self as streams, Reader};
use crate::{story, story_page, workstream_page};
use serde_json::{Value, json};
use std::collections::HashMap;

fn open(cx: &Context, node: &str) -> Result<(Tree, NodeIx)> {
    let tree = load_tree(&cx.config.root()?)?;
    let ix = resolve_node(&tree, node)?;
    Ok((tree, ix))
}

fn reader<'a>(cx: &'a Context) -> Reader<'a> {
    Reader { pdf: cx.pdf, tool_dir: &cx.config.tool_dir, now: cx.cx().now() }
}

/// Upstream's `nodeMeetings`: the meetings a node links to, as the page of workstreams marks them. The meetings
/// folder is asked for only when the node links to one.
fn node_meetings(cx: &Context, tree: &Tree, node: &TreeNode) -> Result<Vec<Value>> {
    if meetings::count_links(node)? == 0 {
        return Ok(Vec::new());
    }
    let all = meetings::all_meetings(&cx.config.meetings_dir()?, tree.all.iter())?;
    Ok(meetings::resolved_links(node, &all)?
        .iter()
        .map(|r| {
            let view = meetings::link_view(r);
            let kept = |key: &str| view.get(key).filter(|v| !v.is_null()).cloned();
            json!({ "title": kept("title").unwrap_or_else(|| json!("")), "date": kept("date") })
        })
        .collect())
}

pub fn detect(cx: &Context, node: &str) -> Result<Value> {
    let (tree, ix) = open(cx, node)?;
    let node = tree.node(ix);
    Ok(streams::detect_workstreams(&reader(cx), node, node_meetings(cx, &tree, node)?)?.json())
}

pub fn pages(cx: &Context, node: &str, version: &str, pages: Option<&str>) -> Result<Value> {
    let (tree, ix) = open(cx, node)?;
    streams::version_pages(&reader(cx), tree.node(ix), version, &page_list(pages, "--pages")?)
}

pub fn pictures(cx: &Context, node: &str, version: &str, pages: Option<&str>) -> Result<Value> {
    let (tree, ix) = open(cx, node)?;
    let soffice = || cx.config.need(&crate::brand::env("SOFFICE_COMMAND"), "LibreOffice's soffice, e.g. /opt/homebrew/bin/soffice");
    let studio = Studio { pdf: cx.pdf, renderer: cx.renderer, soffice: &soffice, tool_dir: &cx.config.tool_dir, nodes: &tree.all };
    let version = streams::find_version(&reader(cx), tree.node(ix), version)?;
    workstream_page::version_pictures(&studio, tree.node(ix), &version, &page_list(pages, "--pages")?)
}

/// `given` reads what was handed in, after the node is found, as upstream does.
pub fn save(cx: &Context, node: &str, given: impl FnOnce() -> Result<Value>) -> Result<Value> {
    let (mut tree, ix) = open(cx, node)?;
    let given = given()?;
    let answer = streams::save_workstreams(&reader(cx), &mut tree.all[ix], &given)?;
    save_node(&cx.cx(), &mut tree.all[ix])?;
    Ok(answer)
}

pub fn clear(cx: &Context, node: &str) -> Result<Value> {
    let (mut tree, ix) = open(cx, node)?;
    let answer = streams::clear_workstreams(&mut tree.all[ix]);
    save_node(&cx.cx(), &mut tree.all[ix])?;
    Ok(answer)
}

pub fn hide(cx: &Context, node: &str, ids: &[String], hidden: bool) -> Result<Value> {
    let (mut tree, ix) = open(cx, node)?;
    let answer = streams::hide_workstreams(&reader(cx), &mut tree.all[ix], ids, hidden)?;
    save_node(&cx.cx(), &mut tree.all[ix])?;
    Ok(answer)
}

pub fn page(cx: &Context, node: &str) -> Result<Value> {
    let (tree, ix) = open(cx, node)?;
    let node = tree.node(ix);
    let (found, text) = streams::workstreams_with_text(&reader(cx), node, node_meetings(cx, &tree, node)?)?;
    workstream_page::workstream_page(cx.pdf, &cx.config.tool_dir, node, &found, &text)
}

fn language_checked<'a>(command: &str, language: Option<&'a str>) -> Result<Option<&'a str>> {
    match language {
        Some(l) if !story::LANGUAGES.contains(&l) => Err(Error::usage(format!("{command}: --language is one of: {}.", story::LANGUAGES.join(", ")))),
        other => Ok(other),
    }
}

pub fn story_sources(cx: &Context, node: &str, from: Option<&str>, to: Option<&str>, text: bool) -> Result<Value> {
    let (tree, ix) = open(cx, node)?;
    let node = tree.node(ix);
    for (name, value) in [("--from", from), ("--to", to)] {
        if value.is_some_and(|v| !super::mail::is_day(v)) {
            return Err(Error::usage(format!("story sources: {name} is a day written yyyy-MM-dd.")));
        }
    }
    let found = streams::detect_workstreams(&reader(cx), node, node_meetings(cx, &tree, node)?)?;
    story::story_sources(node, &found, from.filter(|f| !f.is_empty()), to.filter(|t| !t.is_empty()), text)
}

pub fn story_save(cx: &Context, node: &str, given: impl FnOnce() -> Result<Value>) -> Result<Value> {
    let (tree, ix) = open(cx, node)?;
    let given = given()?;
    let found = streams::detect_workstreams(&reader(cx), tree.node(ix), Vec::new())?;
    story::save_story(&cx.cx(), tree.node(ix), Some(&found), &given)
}

pub fn story_show(cx: &Context, node: &str, language: Option<&str>) -> Result<Value> {
    let (tree, ix) = open(cx, node)?;
    let language = language_checked("story show", language)?;
    let found = streams::detect_workstreams(&reader(cx), tree.node(ix), Vec::new())?;
    story::show_story(tree.node(ix), Some(&found), language)
}

pub fn story_clear(cx: &Context, node: &str) -> Result<Value> {
    let (tree, ix) = open(cx, node)?;
    story::clear_story(&cx.cx(), tree.node(ix), &trash_home(&tree, ix))
}

fn views(cx: &Context, node: &TreeNode) -> Result<Vec<Value>> {
    let found = streams::detect_workstreams(&reader(cx), node, Vec::new())?;
    story::LANGUAGES.iter().map(|l| story::show_story(node, Some(&found), Some(l))).collect()
}

pub fn story_page(cx: &Context, node: &str) -> Result<Value> {
    let (tree, ix) = open(cx, node)?;
    let node = tree.node(ix);
    story_page::story_page(&cx.config.tool_dir, node, &views(cx, node)?)
}

pub fn story_export(cx: &Context, node: &str, to: Option<&str>, language: Option<&str>, overwrite: bool) -> Result<Value> {
    let (tree, ix) = open(cx, node)?;
    let node = tree.node(ix);
    let Some(to) = to.filter(|t| !t.is_empty()) else { return Err(Error::usage("story export: say where the file goes with --to <file> (an .html file).")) };
    let file = resolve(to);
    if !js_re!(r"(?i)\.html?$").is_match(&file) {
        return Err(Error::usage("story export: the file is an HTML page; give it a name that ends in .html."));
    }
    if !exists(&dirname(&file)) {
        return Err(Error::not_found(format!("There is no folder {}.", dirname(&file))));
    }
    if exists(&file) && !overwrite {
        return Err(Error::conflict(format!("{file} is there already. Use --overwrite to replace it.")));
    }
    let language = language_checked("story export", language)?;
    let views = views(cx, node)?;
    if !views.iter().any(|v| v.get("written").is_some_and(crate::settings::truthy)) {
        return Err(Error::usage(format!("\"{}\" has no story to export yet.", node.path)));
    }
    let mut links: HashMap<String, String> = HashMap::new();
    for entry in crate::emails::read_emails(node)? {
        if let (Some(key), Some(address)) = (entry.email.get("key").and_then(Value::as_str), crate::emails::email_web_link(&entry.email)) {
            links.insert(key.to_string(), address);
        }
    }
    story_page::story_export(node, &views, &links, &file, language, &cx.cx().now())
}

/// For the tests of the rules and of the vectors: parts of the two pages and of the lineage, by themselves.
#[doc(hidden)]
pub mod parts {
    use serde_json::Value;

    /// A chapter's text as the page of the story writes it.
    pub fn story_html(text: &str, references: &[Value]) -> String {
        crate::story_page::html_of(text, references)
    }

    /// The versions of files seen in emails, as upstream's `lineage` answers them.
    pub fn lineage(sightings: &Value) -> Value {
        use crate::lineage::Sighting;
        use crate::workstreams::{link_json, num, page_json};
        use serde_json::json;
        let seen = |s: &Sighting| json!({ "file": s.file, "name": s.name, "size": num(s.size), "at": s.at, "email": s.email, "pages": s.pages });
        let text = |v: &Value, key: &str| v[key].as_str().unwrap_or_default().to_string();
        let given: Vec<Sighting> = sightings
            .as_array()
            .map(|all| {
                all.iter()
                    .map(|s| Sighting {
                        file: text(s, "file"),
                        name: text(s, "name"),
                        size: s["size"].as_f64().unwrap_or(0.0),
                        at: text(s, "at"),
                        email: text(s, "email"),
                        pages: s["pages"].as_array().map(|pages| pages.iter().map(|p| p.as_str().unwrap_or_default().to_string()).collect()),
                    })
                    .collect()
            })
            .unwrap_or_default();
        crate::lineage::lineage(&given)
            .iter()
            .map(|v| {
                json!({
                    "id": v.id, "name": v.name, "label": v.label, "first": v.first, "pages": v.pages, "formats": v.formats,
                    "sightings": v.sightings.iter().map(seen).collect::<Vec<_>>(),
                    "links": v.links.iter().map(link_json).collect::<Vec<_>>(),
                    "changes": v.changes.as_ref().map(|c| json!({ "against": c.against, "pages": c.pages.iter().map(page_json).collect::<Vec<_>>(), "removed": c.removed })),
                    "text": v.text,
                })
            })
            .collect()
    }

    /// The version ending of a name.
    pub fn version_label(name: &str) -> String {
        crate::lineage::version_label(name)
    }

    /// The address of a saved email in Outlook on the web.
    pub fn email_web_link(email: &Value) -> Option<String> {
        email.as_object().and_then(crate::emails::email_web_link)
    }
}
