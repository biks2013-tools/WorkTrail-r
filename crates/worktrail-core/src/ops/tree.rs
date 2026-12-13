//! The commands of the tree itself: `init`, `tree`, `scan`, `adopt`, `refresh`, `top …`, `node …` (without
//! `node claude`), `note …`, `ref …`. Ports of their handlers in src/main.ts.

use super::Context;
use crate::brand::EXECUTABLE;
use crate::documents::{count_documents, shown_documents};
use crate::emails::{count_emails, read_emails};
use crate::errors::{Error, Result};
use crate::meetings::{count_links, read_links};
use crate::paths::{basename, exists, join};
use crate::store::{self, Adoption, NOTES_FILE, NodeIx, Tree, load_tree, node_summary, resolve_node, resolve_parent, save_node, subtree};
use crate::text::{js_trim, norm};
use serde_json::{Value, json};
use std::io::Write;
use worktrail_contract::*;

fn root(cx: &Context) -> Result<String> {
    cx.config.root()
}

pub fn init(cx: &Context) -> Result<InitResult> {
    let (root, created) = store::init_root(&cx.cx(), &root(cx)?)?;
    Ok(InitResult { root, created })
}

struct Counts {
    meetings: usize,
    emails: usize,
    documents: usize,
    references: usize,
}

fn counts(tree: &Tree, ix: NodeIx) -> Result<Counts> {
    let node = tree.node(ix);
    Ok(Counts { meetings: count_links(node)?, emails: count_emails(node)?, documents: count_documents(node)?, references: node.data.refs().len() })
}

fn tree_json(tree: &Tree, ix: NodeIx, depth: u64) -> Result<TreeEntry> {
    let c = counts(tree, ix)?;
    let mut children = Vec::new();
    if depth > 0 {
        for child in &tree.node(ix).children {
            children.push(tree_json(tree, *child, depth - 1)?);
        }
    }
    Ok(TreeEntry { summary: node_summary(tree.node(ix)), meetings: c.meetings, emails: c.emails, documents: c.documents, references: c.references, children })
}

fn tree_text(tree: &Tree, nodes: &[NodeIx], depth: u64, prefix: &str, lines: &mut Vec<String>) -> Result<()> {
    for (index, ix) in nodes.iter().enumerate() {
        let node = tree.node(*ix);
        let last = index == nodes.len() - 1;
        let c = counts(tree, *ix)?;
        let part = |n: usize, word: &str| if n > 0 { format!("{n} {word}{}", if n > 1 { "s" } else { "" }) } else { String::new() };
        let parts: Vec<String> =
            [part(c.meetings, "meeting"), part(c.emails, "email"), part(c.documents, "document"), part(c.references, "ref")].into_iter().filter(|p| !p.is_empty()).collect();
        let status = format!(
            "{}{}{}",
            node.data.status().filter(|s| !s.is_empty()).map(|s| format!(" ({s})")).unwrap_or_default(),
            if node.data.flag("archived") { " [history]" } else { "" },
            if store::git_state(&node.dir).is_some_and(|g| g.state == "own") { " [git]" } else { "" }
        );
        let extra = if parts.is_empty() { String::new() } else { format!("  — {}", parts.join(", ")) };
        lines.push(format!("{prefix}{}{} [{}]{status}{extra}  @{}", if last { "└── " } else { "├── " }, node.data.title(), node.data.kind(), node.data.id()));
        let under = format!("{prefix}{}", if last { "    " } else { "│   " });
        if depth > 1 {
            tree_text(tree, &node.children, depth - 1, &under, lines)?;
        } else if !node.children.is_empty() {
            lines.push(format!("{under}└── … {} more", node.children.len()));
        }
    }
    Ok(())
}

/// `tree --json`.
pub fn tree(cx: &Context, at: Option<&str>, depth: u64) -> Result<TreeView> {
    let tree = load_tree(&root(cx)?)?;
    let start = match at {
        Some(at) => resolve_parent(&tree, at)?,
        None => None,
    };
    let nodes = match start {
        Some(ix) => tree.node(ix).children.clone(),
        None => tree.children.clone(),
    };
    let mut children = Vec::new();
    for ix in nodes {
        children.push(tree_json(&tree, ix, depth - 1)?);
    }
    Ok(TreeView { root: tree.root.clone(), node: start.map(|ix| node_summary(tree.node(ix))), children })
}

/// `tree` as text.
pub fn tree_as_text(cx: &Context, at: Option<&str>, depth: u64) -> Result<String> {
    let tree = load_tree(&root(cx)?)?;
    let start = match at {
        Some(at) => resolve_parent(&tree, at)?,
        None => None,
    };
    let (first, nodes) = match start {
        Some(ix) => {
            let node = tree.node(ix);
            (format!("{} [{}]  @{}", node.data.title(), node.data.kind(), node.data.id()), node.children.clone())
        }
        None => (tree.root.clone(), tree.children.clone()),
    };
    let mut lines = vec![first];
    tree_text(&tree, &nodes, depth, "", &mut lines)?;
    Ok(lines.join("\n"))
}

/// `scan`: `folder` is absolute; None is the root, with the project collections whose folders are outside it.
pub fn scan(cx: &Context, folder: Option<&str>, depth: u64) -> Result<ScanResult> {
    let depth = i64::try_from(depth).unwrap_or(i64::MAX);
    match folder {
        Some(folder) => store::scan_folder(folder, depth, &[]),
        None => {
            let root = root(cx)?;
            store::scan_folder(&root, depth, &store::read_mounts(&root)?)
        }
    }
}

/// `adopt`: (path from the root, kind).
pub fn adopt(cx: &Context, chosen: Vec<(String, &'static str)>) -> Result<AdoptResult> {
    let chosen: Vec<Adoption> = chosen.into_iter().map(|(path, kind)| Adoption { path, kind }).collect();
    store::adopt_folders(&cx.cx(), &root(cx)?, &chosen)
}

pub fn refresh(cx: &Context, at: Option<&str>, dry_run: bool) -> Result<RefreshView> {
    let root = root(cx)?;
    let tree = load_tree(&root)?;
    let start = match at {
        Some(at) => resolve_parent(&tree, at)?,
        None => None,
    };
    let result = store::refresh_nodes(&cx.cx(), &tree, start, dry_run)?;
    let after = if dry_run { tree.clone() } else { load_tree(&root)? };
    let node = start.map(|ix| {
        let id = tree.node(ix).data.id();
        node_summary(after.all.iter().find(|n| n.data.id() == id).unwrap_or(tree.node(ix)))
    });
    let new_folders = result.plain.iter().filter(|p| p.new).count();
    Ok(RefreshView { node, dry_run, result, new_folders })
}

/// `top add`: the folders are absolute.
pub fn top_add(cx: &Context, folders: &[String], kind: &'static str) -> Result<TopAddResult> {
    store::add_top_folders(&cx.cx(), &root(cx)?, folders, kind)
}

pub fn top_remove(cx: &Context, node: &str) -> Result<TopRemoved> {
    let tree = load_tree(&root(cx)?)?;
    let ix = resolve_node(&tree, node)?;
    let found = tree.node(ix);
    if !found.external {
        return Err(Error::usage(format!(
            "\"{}\" is not a project collection whose folder is outside the root. To remove a node: {EXECUTABLE} node remove",
            found.path
        )));
    }
    store::remove_top_folder(&tree, &found.dir)?;
    Ok(TopRemoved { removed: found.path.clone(), folder: found.dir.clone(), nodes: subtree(&tree, ix).len() })
}

pub fn top_list(cx: &Context) -> Result<Vec<TopListed>> {
    let tree = load_tree(&root(cx)?)?;
    Ok(tree
        .mounts
        .iter()
        .map(|m| TopListed {
            folder: m.dir.clone(),
            present: m.present,
            node: tree.children.iter().find(|ix| tree.node(**ix).dir == m.dir).map(|ix| node_summary(tree.node(*ix))),
        })
        .collect())
}

pub fn node_add(cx: &Context, parent: &str, title: &str, kind: &'static str, status: Option<&str>, tags: &[String]) -> Result<NodeSummary> {
    let mut tree = load_tree(&root(cx)?)?;
    let parent = resolve_parent(&tree, parent)?;
    let ix = store::add_node(&cx.cx(), &mut tree, parent, title, kind, status, tags)?;
    Ok(node_summary(tree.node(ix)))
}

fn ref_view(tree: &Tree, ix: NodeIx) -> RefView {
    let outgoing = tree
        .node(ix)
        .data
        .refs()
        .into_iter()
        .map(|r| OutgoingRef {
            to: match tree.all.iter().find(|n| n.data.id() == r.to) {
                Some(target) => RefTarget::Node(node_summary(target)),
                None => RefTarget::Missing { id: r.to.clone(), missing: true },
            },
            note: r.note,
            added: r.added,
        })
        .collect();
    let incoming = store::incoming_refs(tree, ix).into_iter().map(|(from, r)| IncomingRef { from: node_summary(tree.node(from)), note: r.note, added: r.added }).collect();
    RefView { outgoing, incoming }
}

pub fn node_show(cx: &Context, node: &str) -> Result<NodeShown> {
    let tree = load_tree(&root(cx)?)?;
    let ix = resolve_node(&tree, node)?;
    let found = tree.node(ix);
    let notes = join(&found.dir, NOTES_FILE);
    let field = |object: &Object, key: &str| object.get(key).cloned().unwrap_or(Value::Null);
    let meetings = read_links(found)?
        .into_iter()
        .map(|(_, link)| ShownMeeting { title: field(&link, "title"), date: field(&link, "date"), folder: field(&link, "folder"), note: field(&link, "note") })
        .collect();
    let emails = read_emails(found)?
        .into_iter()
        .map(|e| ShownEmail {
            key: e.email.get("key").cloned(),
            subject: e.email.get("subject").cloned(),
            from: e.email.get("from").cloned(),
            sent: e.email.get("sent").cloned(),
            attachments: match e.email.get("attachments") {
                Some(Value::Array(items)) => items.iter().filter(|a| a.get("file").and_then(Value::as_str).is_some_and(|f| !f.is_empty())).count(),
                _ => 0,
            },
        })
        .collect();
    Ok(NodeShown {
        summary: node_summary(found),
        created: found.data.or_null("created"),
        updated: found.data.or_null("updated"),
        mail_checked: found.data.or_null("mailChecked"),
        mailbox_folder: found.data.or_null("mailboxFolder"),
        parent: found.parent.map(|p| node_summary(tree.node(p))),
        children: found.children.iter().map(|c| node_summary(tree.node(*c))).collect(),
        references: ref_view(&tree, ix),
        notes: exists(&notes).then_some(notes),
        meetings,
        documents: shown_documents(found)?,
        emails,
    })
}

/// What `node set` may change; at least one must be given.
#[derive(Debug, Default)]
pub struct NodeChange {
    pub title: Option<String>,
    pub kind: Option<&'static str>,
    /// "" takes the status away.
    pub status: Option<String>,
    pub tags: Vec<String>,
    pub untags: Vec<String>,
}

pub fn node_set(cx: &Context, node: &str, change: NodeChange) -> Result<NodeSummary> {
    let mut tree = load_tree(&root(cx)?)?;
    let ix = resolve_node(&tree, node)?;
    if change.title.is_none() && change.kind.is_none() && change.status.is_none() && change.tags.len() + change.untags.len() == 0 {
        return Err(Error::usage("Nothing to change: give --title, --kind, --status, --tag or --untag."));
    }
    let data = &mut tree.all[ix].data;
    if let Some(kind) = change.kind {
        data.set("kind", json!(kind));
    }
    if let Some(status) = &change.status {
        if status.is_empty() {
            data.delete("status");
        } else {
            data.set("status", json!(status));
        }
    }
    let mut tags: Vec<String> = Vec::new();
    for tag in data.tags().into_iter().chain(change.tags.iter().cloned()) {
        if !tags.contains(&tag) {
            tags.push(tag);
        }
    }
    tags.retain(|t| !change.untags.contains(t));
    data.set("tags", json!(tags));
    save_node(&cx.cx(), &mut tree.all[ix])?;
    let folder = match &change.title {
        Some(title) => store::rename_node(&cx.cx(), &mut tree, ix, title)?,
        None => tree.node(ix).dir.clone(),
    };
    // As upstream: the summary is the node's as it was read, with the folder it has now.
    let mut summary = node_summary(tree.node(ix));
    summary.folder = folder;
    Ok(summary)
}

pub fn node_rename(cx: &Context, node: &str, title: &str) -> Result<Renamed> {
    let mut tree = load_tree(&root(cx)?)?;
    let ix = resolve_node(&tree, node)?;
    let folder = store::rename_node(&cx.cx(), &mut tree, ix, title)?;
    Ok(Renamed { id: tree.node(ix).data.id().to_string(), title: tree.node(ix).data.title().to_string(), folder })
}

pub fn node_move(cx: &Context, node: &str, parent: &str) -> Result<Moved> {
    let tree = load_tree(&root(cx)?)?;
    let ix = resolve_node(&tree, node)?;
    let folder = store::move_node(&tree, ix, resolve_parent(&tree, parent)?)?;
    let moved = tree.node(ix);
    Ok(Moved { id: moved.data.id().to_string(), title: moved.data.title().to_string(), from: moved.dir.clone(), folder })
}

fn broken_by(tree: &Tree, leaving: &[NodeIx]) -> Vec<BrokenRef> {
    leaving
        .iter()
        .flat_map(|n| {
            store::incoming_refs(tree, *n)
                .into_iter()
                .filter(|(from, _)| !leaving.contains(from))
                .map(|(from, _)| BrokenRef { from: tree.node(from).path.clone(), to: tree.node(*n).path.clone() })
                .collect::<Vec<_>>()
        })
        .collect()
}

/// Moves a node and the nodes under it to the trash. Nothing is erased. Without `confirm` it only says what
/// would go.
pub fn node_remove(cx: &Context, node: &str, confirm: bool) -> Result<Removed> {
    let tree = load_tree(&root(cx)?)?;
    let ix = resolve_node(&tree, node)?;
    let found = tree.node(ix);
    let removed = subtree(&tree, ix);
    if found.external {
        return Err(Error::usage(format!(
            "\"{}\" is a project collection whose folder is outside the root ({}). Take it out of the tree with: {EXECUTABLE} top remove",
            found.path, found.dir
        )));
    }
    if !confirm {
        return Err(Error::usage(format!("This moves \"{}\" and {} node(s) under it to the trash. Repeat with --confirm.", found.path, removed.len() - 1)));
    }
    let references_now_broken = broken_by(&tree, &removed);
    let moved_to = store::to_trash(&cx.cx(), &store::trash_home(&tree, ix), &found.dir)?;
    Ok(Removed { removed: removed.iter().map(|n| tree.node(*n).path.clone()).collect(), moved_to, references_now_broken })
}

pub fn node_release(cx: &Context, node: &str) -> Result<Released> {
    let tree = load_tree(&root(cx)?)?;
    let ix = resolve_node(&tree, node)?;
    let references_now_broken = broken_by(&tree, &subtree(&tree, ix));
    Ok(Released { released: store::release_node(&tree, ix)?, references_now_broken })
}

/// A mark of a node that only says where lists show it: `hidden` or `archived`, set or taken away.
fn node_mark(cx: &Context, node: &str, key: &str, on: bool) -> Result<NodeSummary> {
    let mut tree = load_tree(&root(cx)?)?;
    let ix = resolve_node(&tree, node)?;
    if on {
        tree.all[ix].data.set(key, json!(true));
    } else {
        tree.all[ix].data.delete(key);
    }
    save_node(&cx.cx(), &mut tree.all[ix])?;
    Ok(node_summary(tree.node(ix)))
}

pub fn node_hide(cx: &Context, node: &str) -> Result<NodeSummary> {
    node_mark(cx, node, "hidden", true)
}

pub fn node_unhide(cx: &Context, node: &str) -> Result<NodeSummary> {
    node_mark(cx, node, "hidden", false)
}

pub fn node_archive(cx: &Context, node: &str) -> Result<NodeSummary> {
    node_mark(cx, node, "archived", true)
}

pub fn node_unarchive(cx: &Context, node: &str) -> Result<NodeSummary> {
    node_mark(cx, node, "archived", false)
}

/// `node order <parent>|/ [<child>...]`: the named children first, in that order; none named forgets the order.
pub fn node_order(cx: &Context, parent: &str, named: &[String]) -> Result<Ordered> {
    let mut tree = load_tree(&root(cx)?)?;
    let parent = resolve_parent(&tree, parent)?;
    let siblings: Vec<NodeIx> = match parent {
        Some(p) => tree.node(p).children.clone(),
        None => tree.children.clone(),
    };
    let mut first: Vec<NodeIx> = Vec::new();
    for name in named {
        // A child by its id, by its path, or by its name among the children of this parent.
        let wanted = js_trim(name);
        let own: Vec<NodeIx> = siblings
            .iter()
            .copied()
            .filter(|ix| {
                let n = tree.node(*ix);
                format!("@{}", n.data.id()) == wanted || n.path == wanted || norm(basename(&n.dir)) == norm(wanted) || norm(n.data.title()) == norm(wanted)
            })
            .collect();
        if own.len() != 1 {
            let under = match parent {
                Some(p) => format!("\"{}\"", tree.node(p).path),
                None => "the top level".to_string(),
            };
            return Err(Error::usage(format!("node order: \"{name}\" is not one node directly under {under}.")));
        }
        if first.contains(&own[0]) {
            return Err(Error::usage("node order: a node is named twice."));
        }
        first.push(own[0]);
    }
    let children = store::order_children(&cx.cx(), &mut tree, parent, &first)?;
    Ok(Ordered {
        parent: parent.map(|p| tree.node(p).path.clone()).unwrap_or_else(|| "/".to_string()),
        ordered: !first.is_empty(),
        children: children.iter().map(|c| node_summary(tree.node(*c))).collect(),
    })
}

pub fn note_add(cx: &Context, node: &str, text: &str) -> Result<NoteAdded> {
    let mut tree = load_tree(&root(cx)?)?;
    let ix = resolve_node(&tree, node)?;
    let text = js_trim(text);
    if text.is_empty() {
        return Err(Error::usage("The note is empty."));
    }
    let heading = cx.clock.local(cx.clock.now()).strftime("%Y-%m-%d %H:%M").to_string();
    let file = join(&tree.node(ix).dir, NOTES_FILE);
    let start = if exists(&file) { "\n".to_string() } else { format!("# {}\n\n", tree.node(ix).data.title()) };
    let mut notes = std::fs::OpenOptions::new().create(true).append(true).open(&file)?;
    notes.write_all(format!("{start}## {heading}\n\n{text}\n").as_bytes())?;
    save_node(&cx.cx(), &mut tree.all[ix])?;
    Ok(NoteAdded { node: tree.node(ix).path.clone(), notes: file, added: heading })
}

pub fn note_show(cx: &Context, node: &str) -> Result<NoteShown> {
    let tree = load_tree(&root(cx)?)?;
    let found = tree.node(resolve_node(&tree, node)?);
    let file = join(&found.dir, NOTES_FILE);
    let there = exists(&file);
    Ok(NoteShown { node: found.path.clone(), text: if there { std::fs::read_to_string(&file)? } else { String::new() }, notes: there.then_some(file) })
}

pub fn ref_add(cx: &Context, from: &str, to: &str, note: Option<&str>) -> Result<RefAdded> {
    let mut tree = load_tree(&root(cx)?)?;
    let from = resolve_node(&tree, from)?;
    let to = resolve_node(&tree, to)?;
    if from == to {
        return Err(Error::usage("A node cannot reference itself."));
    }
    let target = tree.node(to).data.id().to_string();
    let mut refs = match tree.all[from].data.0.get("refs") {
        Some(Value::Array(items)) => items.clone(),
        _ => Vec::new(),
    };
    match refs.iter_mut().find(|r| r.get("to").and_then(Value::as_str) == Some(target.as_str())) {
        Some(existing) => match note {
            None => return Err(Error::conflict(format!("\"{}\" already references \"{}\".", tree.node(from).path, tree.node(to).path))),
            Some(note) => existing["note"] = json!(note),
        },
        None => {
            let mut added = Object::new();
            added.insert("to".into(), json!(target));
            if let Some(note) = note {
                added.insert("note".into(), json!(note));
            }
            added.insert("added".into(), json!(cx.cx().now()));
            refs.push(Value::Object(added));
        }
    }
    tree.all[from].data.set("refs", Value::Array(refs));
    save_node(&cx.cx(), &mut tree.all[from])?;
    Ok(RefAdded { from: node_summary(tree.node(from)), to: node_summary(tree.node(to)), note: note.map(str::to_string) })
}

pub fn ref_remove(cx: &Context, from: &str, target: &str) -> Result<RefRemoved> {
    let mut tree = load_tree(&root(cx)?)?;
    let from = resolve_node(&tree, from)?;
    // A reference whose target is gone can only be named by its id.
    let gone = target.strip_prefix('@').filter(|id| !tree.all.iter().any(|n| n.data.id() == *id));
    let id = match gone {
        Some(id) => id.to_string(),
        None => tree.node(resolve_node(&tree, target)?).data.id().to_string(),
    };
    let refs = match tree.all[from].data.0.get("refs") {
        Some(Value::Array(items)) => items.clone(),
        _ => Vec::new(),
    };
    let to_of = |r: &Value| r.get("to").and_then(Value::as_str).map(str::to_string);
    if !refs.iter().any(|r| to_of(r).as_deref() == Some(id.as_str())) {
        return Err(Error::not_found(format!("\"{}\" has no reference to {target}.", tree.node(from).path)));
    }
    let kept: Vec<Value> = refs.into_iter().filter(|r| to_of(r).as_deref() != Some(id.as_str())).collect();
    tree.all[from].data.set("refs", Value::Array(kept));
    save_node(&cx.cx(), &mut tree.all[from])?;
    Ok(RefRemoved { from: tree.node(from).path.clone(), removed: id })
}

pub fn ref_list(cx: &Context, node: &str) -> Result<RefListed> {
    let tree = load_tree(&root(cx)?)?;
    let ix = resolve_node(&tree, node)?;
    Ok(RefListed { node: node_summary(tree.node(ix)), refs: ref_view(&tree, ix) })
}
