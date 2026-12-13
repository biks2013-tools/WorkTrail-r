//! The commands of the settings, the assistant, its prompts and its skills: `config …`, `assistant …`,
//! `prompt …`, `skill …`, `node claude`. Ports of their handlers in src/main.ts.

use super::Context;
use crate::errors::{Error, Result};
use crate::prompts::{self, Changes, Level};
use crate::settings::{self, Agent, Focus};
use crate::skills;
use crate::store::{Tree, load_tree, node_summary, resolve_node};
use crate::text::js_trim;
use serde_json::{Value, json};

pub fn config_show(cx: &Context) -> Value {
    settings::show_config(cx.config)
}

pub fn config_set(cx: &Context, key: &str, value: &str) -> Result<Value> {
    settings::set_config(cx.config, key, value)
}

pub fn config_unset(cx: &Context, key: &str) -> Result<Value> {
    settings::unset_config(cx.config, key)
}

pub fn config_check(cx: &Context) -> Value {
    settings::check_config(cx.config, cx.programs)
}

fn agent<'a>(cx: &'a Context) -> Agent<'a> {
    Agent { config: cx.config, programs: cx.programs, cli: cx.program.as_deref() }
}

pub fn assistant_providers(cx: &Context, only: Option<&str>, configured: bool) -> Result<Value> {
    settings::assistant_providers(&agent(cx), only, configured)
}

pub fn assistant_use(cx: &Context, provider: &str, model: &str) -> Result<Value> {
    settings::assistant_use(&agent(cx), provider, model)
}

pub fn assistant_tools(cx: &Context) -> Result<Value> {
    settings::assistant_tools(&agent(cx))
}

/// Switches tools of the assistant on (`on`) or off, by name.
pub fn assistant_switch(cx: &Context, names: &[String], on: bool) -> Result<Value> {
    settings::assistant_switch(&agent(cx), names, on)
}

pub fn assistant_test(cx: &Context, provider: Option<&str>, model: Option<&str>) -> Result<Value> {
    settings::assistant_test(&agent(cx), provider, model)
}

/// The node a question is about: none for "/" (the whole tree).
fn focus_of(cx: &Context, at: &str) -> Result<Option<Focus>> {
    if js_trim(at) == "/" {
        return Ok(None);
    }
    let tree = load_tree(&cx.config.root()?)?;
    let node = tree.node(resolve_node(&tree, at)?);
    Ok(Some(Focus { id: node.data.id().to_string(), path: node.path.clone() }))
}

pub fn assistant_ask(cx: &Context, at: &str, text: &str, fresh: bool) -> Result<Value> {
    settings::assistant_ask(&agent(cx), focus_of(cx, at)?.as_ref(), text, fresh)
}

pub fn assistant_conversations(cx: &Context) -> Result<Value> {
    let keys = settings::assistant_conversations(&agent(cx))?;
    let tree = load_tree(&cx.config.root()?)?;
    let rows: Vec<Value> = keys
        .into_iter()
        .map(|key| {
            if key == "tree" {
                return Ok(json!({ "key": key, "node": null }));
            }
            let node = tree.all.iter().find(|n| format!("node:{}", n.data.id()) == key);
            let summary = match node {
                Some(node) => serde_json::to_value(node_summary(node)).map_err(|e| Error::internal(e.to_string()))?,
                None => json!({ "id": crate::text::utf16_slice(&key, 5, usize::MAX), "missing": true }),
            };
            Ok(json!({ "key": key, "node": summary }))
        })
        .collect::<Result<_>>()?;
    Ok(Value::Array(rows))
}

pub fn assistant_conversation(cx: &Context, at: &str, id: Option<u64>) -> Result<Value> {
    settings::assistant_history(&agent(cx), focus_of(cx, at)?.as_ref(), id)
}

pub fn assistant_history(cx: &Context, at: &str) -> Result<Value> {
    settings::assistant_past(&agent(cx), focus_of(cx, at)?.as_ref())
}

pub fn assistant_move(cx: &Context, from: &str, to: &str) -> Result<Value> {
    let from = focus_of(cx, from)?;
    settings::assistant_move(&agent(cx), from.as_ref(), focus_of(cx, to)?.as_ref())
}

pub fn assistant_forget(cx: &Context, at: &str, id: u64) -> Result<Value> {
    settings::assistant_forget(&agent(cx), focus_of(cx, at)?.as_ref(), id)
}

pub fn node_claude(cx: &Context, at: &str, dry_run: bool) -> Result<Value> {
    let tree = load_tree(&cx.config.root()?)?;
    let node = tree.node(resolve_node(&tree, at)?);
    settings::open_claude(cx.config, cx.programs, node.data.title(), &node.dir, dry_run)
}

pub fn skill_list(cx: &Context) -> Result<Value> {
    Ok(Value::Array(skills::list_skills(&cx.config.tool_dir)?))
}

pub fn skill_show(cx: &Context, name: &str, file: Option<&str>) -> Result<Value> {
    skills::show_skill(&cx.config.tool_dir, name, file)
}

/// `folder` is an absolute path.
pub fn skill_add(cx: &Context, folder: &str, name: Option<&str>) -> Result<Value> {
    skills::add_skill(&cx.config.tool_dir, folder, name)
}

pub fn skill_remove(cx: &Context, name: &str) -> Result<Value> {
    skills::remove_skill(&cx.config.tool_dir, name)
}

/// The level a `prompt` command is about: the application's (no node; the tree is not needed) or a node's.
fn level<'a>(cx: &'a Context, at: Option<&str>) -> Result<(Tree, Level<'a>)> {
    match at {
        None => Ok((Tree { root: String::new(), children: Vec::new(), all: Vec::new(), mounts: Vec::new() }, Level { tool_dir: &cx.config.tool_dir, node: None })),
        Some(at) => {
            let tree = load_tree(&cx.config.root()?)?;
            let node = resolve_node(&tree, at)?;
            Ok((tree, Level { tool_dir: &cx.config.tool_dir, node: Some(node) }))
        }
    }
}

/// `--show` as the command line gives it.
pub fn prompt_places(value: &str) -> Result<Vec<String>> {
    prompts::places(value)
}

pub fn prompt_list(cx: &Context, at: Option<&str>) -> Result<Value> {
    let (tree, level) = level(cx, at)?;
    prompts::list_prompts(&tree, &level)
}

pub fn prompt_add(cx: &Context, at: Option<&str>, name: &str, title: &str, text: &str, show: Option<&[String]>) -> Result<Value> {
    let (mut tree, level) = level(cx, at)?;
    prompts::add_prompt(&cx.cx(), &mut tree, &level, name, title, text, show)
}

pub fn prompt_update(cx: &Context, at: Option<&str>, name: &str, changes: &Changes) -> Result<Value> {
    let (mut tree, level) = level(cx, at)?;
    prompts::update_prompt(&cx.cx(), &mut tree, &level, name, changes)
}

pub fn prompt_remove(cx: &Context, at: Option<&str>, name: &str) -> Result<Value> {
    let (mut tree, level) = level(cx, at)?;
    prompts::remove_prompt(&cx.cx(), &mut tree, &level, name)
}

/// Switches a prompt that comes from above on (`on`) or off at the level.
pub fn prompt_switch(cx: &Context, at: Option<&str>, name: &str, on: bool) -> Result<Value> {
    let (mut tree, level) = level(cx, at)?;
    prompts::switch_prompt(&cx.cx(), &mut tree, &level, name, on)
}

pub use crate::prompts::Changes as PromptChanges;
