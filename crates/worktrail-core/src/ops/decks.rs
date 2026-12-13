//! The commands of decks: `deck build`, `deck export`, `deck shots`. Ports of their handlers in src/main.ts.

use super::Context;
use crate::decks::{self, Scripts};
use crate::errors::{Error, Result};
use crate::page_pictures::{page_list, save_pictures};
use crate::store::{NodeIx, Tree, load_tree, resolve_node, save_node};
use serde_json::{Value, json};

fn open(cx: &Context, node: &str) -> Result<(Tree, NodeIx)> {
    let tree = load_tree(&cx.config.root()?)?;
    let ix = resolve_node(&tree, node)?;
    Ok((tree, ix))
}

/// The deck's HTML is read only after the node is found, as upstream does.
pub fn deck_build(cx: &Context, node: &str, name: &str, html: impl FnOnce() -> Result<String>, theme: Option<&str>, overwrite: bool) -> Result<Value> {
    let (mut tree, ix) = open(cx, node)?;
    let html = html()?;
    let node_of = || cx.config.need(&crate::brand::env("APP_NODE"), "the Node.js that runs the scripts of decks, e.g. /opt/homebrew/bin/node");
    let scripts = Scripts { programs: cx.programs, tool_dir: &cx.config.tool_dir, node: &node_of };
    let built = decks::build_deck(&scripts, tree.node(ix), name, &html, theme, overwrite)?;
    save_node(&cx.cx(), &mut tree.all[ix])?;
    Ok(built)
}

pub fn deck_export(cx: &Context, node: &str, name: &str, to: Option<&str>, overwrite: bool) -> Result<Value> {
    let (mut tree, ix) = open(cx, node)?;
    let node_of = || cx.config.need(&crate::brand::env("APP_NODE"), "the Node.js that runs the scripts of decks, e.g. /opt/homebrew/bin/node");
    let scripts = Scripts { programs: cx.programs, tool_dir: &cx.config.tool_dir, node: &node_of };
    let exported = decks::export_deck(&scripts, tree.node(ix), name, to, overwrite)?;
    save_node(&cx.cx(), &mut tree.all[ix])?;
    Ok(exported)
}

/// Pictures of a deck's slides; with `save` among the node's documents, with `work` in a working folder of a task.
pub fn deck_shots(cx: &Context, node: &str, name: &str, slides: Option<&str>, save: bool, work: Option<&str>, overwrite: bool) -> Result<Value> {
    let (mut tree, ix) = open(cx, node)?;
    let slides = page_list(slides, "--slides")?;
    if work.is_some() && save {
        return Err(Error::usage("--save and --work: one or the other"));
    }
    let node_of = || cx.config.need(&crate::brand::env("APP_NODE"), "the Node.js that runs the scripts of decks, e.g. /opt/homebrew/bin/node");
    let scripts = Scripts { programs: cx.programs, tool_dir: &cx.config.tool_dir, node: &node_of };
    let shots = decks::deck_shots(&scripts, tree.node(ix), name, &slides)?;
    let saved = if work.is_some() || save {
        let files: Vec<(usize, String)> = shots.shots.iter().map(|s| (s.slide as usize, s.file.clone())).collect();
        let total = shots.slides.map_or(shots.shots.len(), |n| n as usize);
        Some(save_pictures(tree.node(ix), &shots.name, &files, total, overwrite, work)?)
    } else {
        None
    };
    if save && work.is_none() {
        save_node(&cx.cx(), &mut tree.all[ix])?;
    }
    let rows: Vec<Value> = shots
        .shots
        .iter()
        .enumerate()
        .map(|(i, s)| match &saved {
            Some(saved) => json!({ "slide": s.slide, "file": s.file, "saved": saved[i] }),
            None => json!({ "slide": s.slide, "file": s.file }),
        })
        .collect();
    Ok(json!({ "node": shots.node, "name": shots.name, "slides": shots.slides, "shots": rows }))
}
