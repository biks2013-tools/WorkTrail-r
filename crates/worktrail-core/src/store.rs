//! Port of src/store.ts: the tree on disk — nodes, ids, path resolution, add / rename / move / trash, scan,
//! adopt, release, refresh.
//!
//! Where upstream holds a node by reference (`TreeNode`, with `parent` and `children`), this holds it by its
//! place in `Tree::all` (`NodeIx`). `node.json` is an object that keeps its keys' order and the keys this program
//! does not know (`NodeData`).

use crate::errors::{Error, Result};
use crate::json::{read_object, write_json};
use crate::paths::{SEP, basename, dirname, exists, is_dir, join};
use crate::ports::{Clock, Ids, iso};
use crate::text::{compare, js_trim, nfc, norm, safe_name};
use serde_json::{Value, json};
use worktrail_contract::{
    AdoptResult, Adopted, GitState, NodeSummary, Object, PlainFolder, Reconnected, RefreshFolder, RefreshResult, ReleasedNode, Retitled, ScanResult,
    ScannedFolder, ScannedNode, TopAddResult, TopAdded,
};

pub const MARKER: &str = "worktree.json";
pub const NODE_FILE: &str = "node.json";
pub const NOTES_FILE: &str = "notes.md";
/// What `node.json` is renamed to when a node is taken out of the tree and its folder stays.
pub const RELEASED_FILE: &str = "node.released.json";
pub const MEETINGS_DIR: &str = "_meetings";
pub const EMAILS_DIR: &str = "_emails";
pub const TRASH_DIR: &str = ".trash";
/// In a trash folder: where each thing was and when it was removed, by its name in the trash.
pub const TRASH_INDEX: &str = ".index.json";

pub const KINDS: [&str; 3] = ["folder", "project", "topic"];

/// What the functions that write need from outside: the time and new ids.
pub struct Cx<'a> {
    pub clock: &'a dyn Clock,
    pub ids: &'a dyn Ids,
}

impl Cx<'_> {
    /// Port of `now`.
    pub fn now(&self) -> String {
        iso(self.clock.now())
    }

    /// Port of `newId`.
    pub fn new_id(&self) -> String {
        const ID_ALPHABET: &[u8] = b"abcdefghjkmnpqrstuvwxyz23456789";
        self.ids.random().iter().map(|byte| ID_ALPHABET[*byte as usize % ID_ALPHABET.len()] as char).collect()
    }
}

/// A reference from one node to another (`refs` in `node.json`).
#[derive(Debug, Clone)]
pub struct NodeRef {
    pub to: String,
    pub note: Option<String>,
    pub added: Value,
}

/// The content of a `node.json`, as it is on disk. The fields upstream names are read through the methods; what
/// this program does not know stays where it is.
#[derive(Debug, Clone)]
pub struct NodeData(pub Object);

impl NodeData {
    fn text(&self, key: &str) -> &str {
        self.0.get(key).and_then(Value::as_str).unwrap_or("")
    }

    pub fn id(&self) -> &str {
        self.text("id")
    }

    pub fn kind(&self) -> &str {
        self.text("kind")
    }

    pub fn title(&self) -> &str {
        self.text("title")
    }

    pub fn status(&self) -> Option<&str> {
        self.0.get("status").and_then(Value::as_str)
    }

    /// A field as it is, or `null` (upstream's `?? null`).
    pub fn or_null(&self, key: &str) -> Value {
        self.0.get(key).cloned().unwrap_or(Value::Null)
    }

    pub fn flag(&self, key: &str) -> bool {
        self.0.get(key) == Some(&Value::Bool(true))
    }

    pub fn strings(&self, key: &str) -> Vec<String> {
        match self.0.get(key) {
            Some(Value::Array(items)) => items.iter().filter_map(|v| v.as_str().map(str::to_string)).collect(),
            _ => Vec::new(),
        }
    }

    pub fn tags(&self) -> Vec<String> {
        self.strings("tags")
    }

    pub fn refs(&self) -> Vec<NodeRef> {
        match self.0.get("refs") {
            Some(Value::Array(items)) => items
                .iter()
                .map(|r| NodeRef {
                    to: r.get("to").and_then(Value::as_str).unwrap_or("").to_string(),
                    note: r.get("note").and_then(Value::as_str).map(str::to_string),
                    added: r.get("added").cloned().unwrap_or(Value::Null),
                })
                .collect(),
            _ => Vec::new(),
        }
    }

    /// Sets a field: one that is there keeps its place, a new one goes last (as an assignment does upstream).
    pub fn set(&mut self, key: &str, value: Value) {
        self.0.insert(key.to_string(), value);
    }

    /// Port of `delete data[key]`: the other keys keep their order.
    pub fn delete(&mut self, key: &str) {
        self.0.shift_remove(key);
    }

    /// Upstream's `data.tags ??= []; data.refs ??= []`.
    fn with_lists(mut self) -> Self {
        for key in ["tags", "refs"] {
            if matches!(self.0.get(key), None | Some(Value::Null)) {
                self.0.insert(key.to_string(), json!([]));
            }
        }
        self
    }
}

pub type NodeIx = usize;

#[derive(Debug, Clone)]
pub struct TreeNode {
    pub data: NodeData,
    /// Absolute directory of the node.
    pub dir: String,
    /// Folder names from the root, joined with "/".
    pub path: String,
    pub parent: Option<NodeIx>,
    pub children: Vec<NodeIx>,
    /// A top-level node whose folder is outside the root (listed in the marker's `mounts`).
    pub external: bool,
}

#[derive(Debug, Clone)]
pub struct Mount {
    pub dir: String,
    /// False when the folder or its node.json is gone.
    pub present: bool,
}

#[derive(Debug, Clone)]
pub struct Tree {
    pub root: String,
    pub children: Vec<NodeIx>,
    pub all: Vec<TreeNode>,
    /// The top-level folders outside the root.
    pub mounts: Vec<Mount>,
}

impl Tree {
    pub fn node(&self, ix: NodeIx) -> &TreeNode {
        &self.all[ix]
    }

    fn siblings(&self, parent: Option<NodeIx>) -> &[NodeIx] {
        match parent {
            Some(p) => &self.all[p].children,
            None => &self.children,
        }
    }
}

/// Nodes in the order the user gave (`order`: ids); the ones it does not name after them, as they came (by folder
/// name).
fn in_order(all: &[TreeNode], nodes: Vec<NodeIx>, order: &[String]) -> Vec<NodeIx> {
    if order.is_empty() {
        return nodes;
    }
    let at = |ix: NodeIx| order.iter().position(|id| id == all[ix].data.id()).unwrap_or(usize::MAX);
    let mut placed: Vec<(usize, usize, NodeIx)> = nodes.iter().enumerate().map(|(n, ix)| (at(*ix), n, *ix)).collect();
    placed.sort_by_key(|(place, n, _)| (*place, *n));
    placed.into_iter().map(|(_, _, ix)| ix).collect()
}

fn order_of(object: &Object) -> Vec<String> {
    match object.get("order") {
        Some(Value::Array(items)) => items.iter().filter_map(|v| v.as_str().map(str::to_string)).collect(),
        _ => Vec::new(),
    }
}

/// Gives the nodes under `parent` (None: the top level) their order: `first` come first, as given; the others
/// follow as they were. With nothing in `first`, the order is forgotten (by folder name again). Kept as ids in the
/// parent's node.json, for the top level in the root's marker.
pub fn order_children(cx: &Cx, tree: &mut Tree, parent: Option<NodeIx>, first: &[NodeIx]) -> Result<Vec<NodeIx>> {
    let siblings: Vec<NodeIx> = tree.siblings(parent).to_vec();
    let next: Vec<String> = if first.is_empty() {
        Vec::new()
    } else {
        first.iter().chain(siblings.iter().filter(|n| !first.contains(n))).map(|ix| tree.all[*ix].data.id().to_string()).collect()
    };
    match parent {
        Some(p) => {
            if next.is_empty() {
                tree.all[p].data.delete("order");
            } else {
                tree.all[p].data.set("order", json!(next));
            }
            save_node(cx, &mut tree.all[p])?;
        }
        None => {
            let marker = join(&tree.root, MARKER);
            let mut kept = read_object(&marker)?;
            if next.is_empty() {
                kept.shift_remove("order");
            } else {
                kept.insert("order".to_string(), json!(next));
            }
            write_json(&marker, &kept)?;
        }
    }
    let mut by_name = siblings;
    by_name.sort_by(|a, b| compare(basename(&tree.all[*a].dir), basename(&tree.all[*b].dir)));
    Ok(in_order(&tree.all, by_name, &next))
}

/// The top-level folders outside the root, as the marker lists them. None when the root is not set up.
pub fn read_mounts(root: &str) -> Result<Vec<String>> {
    let marker = join(root, MARKER);
    if !exists(&marker) {
        return Ok(Vec::new());
    }
    Ok(match read_object(&marker)?.get("mounts") {
        Some(Value::Array(items)) => items.iter().filter_map(|v| v.as_str().map(str::to_string)).collect(),
        _ => Vec::new(),
    })
}

fn write_mounts(root: &str, mounts: &[String]) -> Result<()> {
    let marker = join(root, MARKER);
    let mut kept = read_object(&marker)?;
    kept.insert("mounts".to_string(), json!(mounts));
    write_json(&marker, &kept)
}

/// Folders the tree never treats as nodes: its own (`_emails`, `.trash`…) and hidden ones.
pub fn is_reserved(name: &str) -> bool {
    name.starts_with('_') || name.starts_with('.')
}

/// The folders directly in a folder, by name. A folder that is not there has none; one that cannot be read is an
/// error.
pub fn list_dirs(dir: &str) -> Result<Vec<String>> {
    if !exists(dir) {
        return Ok(Vec::new());
    }
    let mut names = Vec::new();
    for entry in std::fs::read_dir(dir)? {
        let entry = entry?;
        if entry.file_type()?.is_dir() {
            names.push(entry.file_name().to_string_lossy().into_owned());
        }
    }
    names.sort_by(|a, b| compare(a, b));
    Ok(names)
}

pub fn init_root(cx: &Cx, root: &str) -> Result<(String, bool)> {
    let marker = join(root, MARKER);
    if exists(&marker) {
        return Ok((root.to_string(), false));
    }
    std::fs::create_dir_all(root)?;
    write_json(&marker, &json!({ "version": 1, "created": cx.now() }))?;
    Ok((root.to_string(), true))
}

pub fn load_tree(root: &str) -> Result<Tree> {
    if !exists(&join(root, MARKER)) {
        return Err(Error::new("not-initialised", format!("{root} is not a {exe} folder. Run: {exe} init", exe = crate::brand::EXECUTABLE)));
    }
    let mut all: Vec<TreeNode> = Vec::new();

    fn read(all: &mut Vec<TreeNode>, node_dir: &str, parent: Option<NodeIx>, external: bool) -> Result<NodeIx> {
        let data = NodeData(read_object(&join(node_dir, NODE_FILE))?).with_lists();
        let name = basename(node_dir);
        let path = match parent {
            Some(p) => format!("{}/{name}", all[p].path),
            None => name.to_string(),
        };
        let order = order_of(&data.0);
        let ix = all.len();
        all.push(TreeNode { data, dir: node_dir.to_string(), path, parent, children: Vec::new(), external });
        let found = scan(all, node_dir, Some(ix))?;
        all[ix].children = in_order(all, found, &order);
        Ok(ix)
    }

    fn scan(all: &mut Vec<TreeNode>, dir: &str, parent: Option<NodeIx>) -> Result<Vec<NodeIx>> {
        let mut nodes = Vec::new();
        for name in list_dirs(dir)? {
            if is_reserved(&name) {
                continue;
            }
            let node_dir = join(dir, &name);
            if !exists(&join(&node_dir, NODE_FILE)) {
                continue;
            }
            nodes.push(read(all, &node_dir, parent, false)?);
        }
        Ok(nodes)
    }

    let mut children = scan(&mut all, root, None)?;
    let mounts: Vec<Mount> = read_mounts(root)?.into_iter().map(|dir| Mount { present: exists(&join(&dir, NODE_FILE)), dir }).collect();
    for mount in &mounts {
        if mount.present {
            children.push(read(&mut all, &mount.dir, None, true)?);
        }
    }
    children.sort_by(|a, b| compare(basename(&all[*a].dir), basename(&all[*b].dir)));
    let order = order_of(&read_object(&join(root, MARKER))?);
    let children = in_order(&all, children, &order);
    Ok(Tree { root: root.to_string(), children, all, mounts })
}

fn matches(node: &TreeNode, segment: &str) -> bool {
    let wanted = norm(segment);
    norm(basename(&node.dir)) == wanted || norm(node.data.title()) == wanted
}

fn one(tree: &Tree, found: Vec<NodeIx>, what: &str) -> Result<NodeIx> {
    match found.len() {
        0 => Err(Error::not_found(format!("No node matches {what}."))),
        1 => Ok(found[0]),
        _ => {
            let named: Vec<String> = found.iter().map(|ix| format!("\"{}\" (@{})", tree.all[*ix].path, tree.all[*ix].data.id())).collect();
            Err(Error::conflict(format!("{what} matches several nodes: {}.", named.join(", "))))
        }
    }
}

/// `/` is the root (None). Otherwise as `resolve_node`.
pub fn resolve_parent(tree: &Tree, arg: &str) -> Result<Option<NodeIx>> {
    if js_trim(arg) == "/" || js_trim(arg).is_empty() {
        return Ok(None);
    }
    resolve_node(tree, arg).map(Some)
}

/// A node from `@id`, a path from the root, or a single name that is unique in the whole tree.
pub fn resolve_node(tree: &Tree, arg: &str) -> Result<NodeIx> {
    let text = js_trim(arg);
    if let Some(id) = text.strip_prefix('@') {
        let found = (0..tree.all.len()).filter(|ix| tree.all[*ix].data.id() == id).collect();
        return one(tree, found, &format!("id {text}"));
    }
    let segments: Vec<&str> = text.split('/').map(js_trim).filter(|s| !s.is_empty()).collect();
    if segments.is_empty() {
        return Err(Error::usage(format!("\"{arg}\" is the root, not a node.")));
    }
    let mut level: Vec<NodeIx> = tree.children.clone();
    let mut current: NodeIx = 0;
    for (index, segment) in segments.iter().enumerate() {
        let found: Vec<NodeIx> = level.iter().copied().filter(|ix| matches(&tree.all[*ix], segment)).collect();
        if found.is_empty() && index == 0 && segments.len() == 1 {
            let anywhere = (0..tree.all.len()).filter(|ix| matches(&tree.all[*ix], segment)).collect();
            return one(tree, anywhere, &format!("\"{segment}\""));
        }
        current = one(tree, found, &format!("\"{}\"", segments[..=index].join("/")))?;
        level = tree.all[current].children.clone();
    }
    Ok(current)
}

pub fn save_node(cx: &Cx, node: &mut TreeNode) -> Result<()> {
    node.data.set("updated", json!(cx.now()));
    write_json(&join(&node.dir, NODE_FILE), &node.data.0)
}

fn free_child_dir(tree: &Tree, parent: Option<NodeIx>, title: &str, except: Option<NodeIx>) -> Result<String> {
    let name = safe_name(title, 80);
    if name.is_empty() {
        return Err(Error::usage(format!("\"{title}\" cannot be used as a title.")));
    }
    let parent_dir = match (except, parent) {
        (Some(e), _) => dirname(&tree.all[e].dir),
        (None, Some(p)) => tree.all[p].dir.clone(),
        (None, None) => tree.root.clone(),
    };
    let clash = tree.siblings(parent).iter().copied().find(|ix| {
        Some(*ix) != except && (norm(basename(&tree.all[*ix].dir)) == norm(&name) || norm(tree.all[*ix].data.title()) == norm(title))
    });
    if let Some(clash) = clash {
        return Err(Error::conflict(format!("\"{}\" already exists.", tree.all[clash].path)));
    }
    let dir = join(&parent_dir, &name);
    let own = except.map(|e| tree.all[e].dir.as_str()).unwrap_or("");
    if exists(&dir) && norm(&dir) != norm(own) {
        return Err(Error::conflict(format!("A folder named \"{name}\" already exists in {parent_dir}.")));
    }
    Ok(dir)
}

pub fn parse_kind(value: Option<&str>) -> Result<&'static str> {
    let Some(value) = value else { return Err(Error::usage(format!("--kind is required: {}.", KINDS.join(", ")))) };
    KINDS.iter().copied().find(|k| *k == value).ok_or_else(|| Error::usage(format!("--kind must be one of {}.", KINDS.join(", "))))
}

fn unique(tags: &[String]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for tag in tags {
        if !out.contains(tag) {
            out.push(tag.clone());
        }
    }
    out
}

pub fn add_node(cx: &Cx, tree: &mut Tree, parent: Option<NodeIx>, title: &str, kind: &str, status: Option<&str>, tags: &[String]) -> Result<NodeIx> {
    let dir = free_child_dir(tree, parent, title, None)?;
    let stamp = cx.now();
    let mut data = Object::new();
    data.insert("id".into(), json!(cx.new_id()));
    data.insert("kind".into(), json!(kind));
    data.insert("title".into(), json!(js_trim(title)));
    data.insert("tags".into(), json!(unique(tags)));
    data.insert("created".into(), json!(stamp));
    data.insert("updated".into(), json!(stamp));
    data.insert("refs".into(), json!([]));
    if let Some(status) = status {
        data.insert("status".into(), json!(status));
    }
    std::fs::create_dir(&dir)?;
    write_json(&join(&dir, NODE_FILE), &data)?;
    // Upstream takes the path from the root's folder, which is wrong under a project collection whose folder is
    // outside the root; here it is the parent's path and the folder's name (deviation, recorded in the project's
    // pending items).
    let path = match parent {
        Some(p) => format!("{}/{}", tree.all[p].path, basename(&dir)),
        None => basename(&dir).to_string(),
    };
    let ix = tree.all.len();
    tree.all.push(TreeNode { data: NodeData(data), dir, path, parent, children: Vec::new(), external: false });
    match parent {
        Some(p) => tree.all[p].children.push(ix),
        None => tree.children.push(ix),
    }
    Ok(ix)
}

/// Changes the title and the folder name.
pub fn rename_node(cx: &Cx, tree: &mut Tree, node: NodeIx, title: &str) -> Result<String> {
    let dir = free_child_dir(tree, tree.all[node].parent, title, Some(node))?;
    tree.all[node].data.set("title", json!(js_trim(title)));
    save_node(cx, &mut tree.all[node])?;
    let old = tree.all[node].dir.clone();
    if dir != old {
        std::fs::rename(&old, &dir)?;
        if tree.all[node].external {
            let mounts: Vec<String> = read_mounts(&tree.root)?.into_iter().map(|m| if m == old { dir.clone() } else { m }).collect();
            write_mounts(&tree.root, &mounts)?;
        }
    }
    Ok(dir)
}

pub fn move_node(tree: &Tree, node: NodeIx, parent: Option<NodeIx>) -> Result<String> {
    let mut above = parent;
    while let Some(p) = above {
        if p == node {
            return Err(Error::conflict(format!("\"{}\" cannot be moved inside itself.", tree.all[node].path)));
        }
        above = tree.all[p].parent;
    }
    let moving = &tree.all[node];
    if parent == moving.parent {
        return Ok(moving.dir.clone());
    }
    if moving.external {
        return Err(Error::conflict(format!(
            "\"{}\" is a project collection whose folder is outside the root ({}); it stays where it is. Take it out of the tree with: {} top remove",
            moving.path,
            moving.dir,
            crate::brand::EXECUTABLE
        )));
    }
    let dir = free_child_dir(tree, parent, basename(&moving.dir), None)?;
    let title_clash = tree.siblings(parent).iter().copied().find(|ix| norm(tree.all[*ix].data.title()) == norm(moving.data.title()));
    if let Some(clash) = title_clash {
        return Err(Error::conflict(format!("\"{}\" already has that title.", tree.all[clash].path)));
    }
    if let Err(error) = std::fs::rename(&moving.dir, &dir) {
        if error.kind() == std::io::ErrorKind::CrossesDevices {
            return Err(Error::conflict(format!("\"{}\" cannot be moved there: the two folders are on different disks.", moving.path)));
        }
        return Err(error.into());
    }
    Ok(dir)
}

/// Where removed things of a node go: the root, or the node's own top-level folder when that is outside the root
/// (same disk).
pub fn trash_home(tree: &Tree, node: NodeIx) -> String {
    let mut top = node;
    while let Some(p) = tree.all[top].parent {
        top = p;
    }
    if tree.all[top].external { tree.all[top].dir.clone() } else { tree.root.clone() }
}

fn inside(a: &str, b: &str) -> bool {
    a == b || a.starts_with(&format!("{b}{SEP}"))
}

/// Makes folders that are anywhere on disk top-level nodes of the tree, in place. A folder that has no
/// `node.json` gets one of the given kind. The root is set up if it was not.
pub fn add_top_folders(cx: &Cx, root: &str, folders: &[String], kind: &str) -> Result<TopAddResult> {
    for folder in folders {
        if !exists(folder) || !is_dir(folder) {
            return Err(Error::not_found(format!("No such folder: {folder}")));
        }
        if is_reserved(basename(folder)) {
            return Err(Error::usage(format!("\"{}\" cannot be a node (names that start with \".\" or \"_\" are reserved).", basename(folder))));
        }
    }
    init_root(cx, root)?;
    let mut added = Vec::new();
    for folder in folders {
        let tree = load_tree(root)?;
        if inside(folder, root) {
            return Err(Error::conflict(format!("{folder} is inside the root; make it a node with: {} adopt", crate::brand::EXECUTABLE)));
        }
        if inside(root, folder) {
            return Err(Error::conflict(format!("{folder} contains the root of the tree.")));
        }
        if let Some(nested) = tree.mounts.iter().find(|m| inside(folder, &m.dir) || inside(&m.dir, folder)) {
            return Err(Error::conflict(if nested.dir == *folder {
                format!("{folder} is a project collection of the tree already.")
            } else {
                format!("{folder} and the project collection in {} are inside one another.", nested.dir)
            }));
        }
        let name = basename(folder);
        let clash = tree.children.iter().copied().find(|ix| norm(basename(&tree.all[*ix].dir)) == norm(name) || norm(tree.all[*ix].data.title()) == norm(name));
        if clash.is_some() || exists(&join(root, name)) {
            let at = clash.map(|ix| format!(" ({})", tree.all[ix].dir)).unwrap_or_default();
            return Err(Error::conflict(format!("The tree already has \"{name}\" at the top level{at}.")));
        }
        let mut created = false;
        if !exists(&join(folder, NODE_FILE)) {
            enroll(cx, folder, kind, false)?;
            created = true;
        }
        let mut mounts: Vec<String> = tree.mounts.iter().map(|m| m.dir.clone()).collect();
        mounts.push(folder.clone());
        write_mounts(root, &mounts)?;
        let after = load_tree(root)?;
        let ix = after.children.iter().copied().find(|ix| after.all[*ix].dir == *folder).ok_or_else(|| Error::internal(format!("{folder} did not become a node")))?;
        added.push(TopAdded { summary: node_summary(&after.all[ix]), node_created: created });
    }
    Ok(TopAddResult { root: root.to_string(), added })
}

/// Takes a top-level folder outside the root out of the tree. The folder and its node.json stay.
pub fn remove_top_folder(tree: &Tree, folder: &str) -> Result<()> {
    let mounts: Vec<String> = tree.mounts.iter().map(|m| m.dir.clone()).filter(|m| m != folder).collect();
    write_mounts(&tree.root, &mounts)
}

/// Moves a folder of the tree into `<root>/.trash/` and returns where it went.
pub fn to_trash(cx: &Cx, root: &str, dir: &str) -> Result<String> {
    let trash = join(root, TRASH_DIR);
    std::fs::create_dir_all(&trash)?;
    let stamp = cx.now().replace([':', '.'], "-");
    // Two things of the same name trashed in the same moment must not land on each other.
    let mut target = join(&trash, &format!("{stamp}-{}", basename(dir)));
    let mut n = 2;
    while exists(&target) {
        target = join(&trash, &format!("{stamp}-{n}-{}", basename(dir)));
        n += 1;
    }
    std::fs::rename(dir, &target)?;
    // Where it was, so that `trash restore` can put it back.
    let index_file = join(&trash, TRASH_INDEX);
    let mut index = if exists(&index_file) { read_object(&index_file)? } else { Object::new() };
    index.insert(basename(&target).to_string(), json!({ "from": dir, "removed": cx.now() }));
    write_json(&index_file, &index)?;
    Ok(target)
}

/// A node and every node under it, the node first.
pub fn subtree(tree: &Tree, node: NodeIx) -> Vec<NodeIx> {
    let mut out = vec![node];
    for child in &tree.all[node].children {
        out.extend(subtree(tree, *child));
    }
    out
}

pub fn incoming_refs(tree: &Tree, target: NodeIx) -> Vec<(NodeIx, NodeRef)> {
    let id = tree.all[target].data.id();
    (0..tree.all.len()).flat_map(|from| tree.all[from].data.refs().into_iter().filter(|r| r.to == id).map(move |r| (from, r))).collect()
}

pub fn node_summary(node: &TreeNode) -> NodeSummary {
    NodeSummary {
        id: node.data.id().to_string(),
        path: node.path.clone(),
        kind: node.data.kind().to_string(),
        title: node.data.title().to_string(),
        status: node.data.status().map(str::to_string),
        tags: node.data.tags(),
        folder: node.dir.clone(),
        external: node.external,
        hidden: node.data.flag("hidden"),
        archived: node.data.flag("archived"),
        git: git_state(&node.dir),
    }
}

/// The folder that holds the `.git` a folder is under (itself or one above it), or nothing. Only looks; git is
/// not run.
fn git_root(dir: &str) -> Option<String> {
    let mut at = dir.to_string();
    loop {
        if exists(&join(&at, ".git")) {
            return Some(at);
        }
        let parent = dirname(&at);
        if parent == at {
            return None;
        }
        at = parent;
    }
}

/// Whether a node's folder is under git: "own" when the folder is a repository itself (it has a `.git`),
/// "inside" when it is within the repository of a folder above it, nothing when it is under none.
pub fn git_state(dir: &str) -> Option<GitState> {
    let root = git_root(dir)?;
    Some(GitState { state: if root == dir { "own" } else { "inside" }.to_string(), root })
}

/// Whether a name ends as a temporary file of `write_json` does (`.tmp-<digits>`).
fn is_tmp(name: &str) -> bool {
    match name.rfind(".tmp-") {
        Some(at) => {
            let digits = &name[at + 5..];
            !digits.is_empty() && digits.chars().all(|c| c.is_ascii_digit())
        }
        None => false,
    }
}

/// The files of a folder that are the user's own: not the tree's files, not hidden, not Office lock files.
pub fn own_file_names(dir: &str) -> Result<Vec<String>> {
    let mut names = Vec::new();
    for entry in std::fs::read_dir(dir)? {
        let entry = entry?;
        let name = entry.file_name().to_string_lossy().into_owned();
        let kept = entry.file_type()?.is_file()
            && !name.starts_with('.')
            && !name.starts_with("~$")
            && name != NODE_FILE
            && name != RELEASED_FILE
            && name != NOTES_FILE
            && name != MARKER
            && !is_tmp(&name);
        if kept {
            names.push(name);
        }
    }
    names.sort_by(|a, b| compare(a, b));
    Ok(names)
}

/// One folder as a candidate, with the folders under it down to `depth` levels.
pub fn scan_entry(dir: &str, path: &str, depth: i64) -> Result<ScannedFolder> {
    let name = basename(dir).to_string();
    let node_file = join(dir, NODE_FILE);
    let mut node = None;
    if exists(&node_file) {
        let data = NodeData(read_object(&node_file)?);
        node = Some(ScannedNode { id: data.or_null("id"), kind: data.or_null("kind"), title: data.or_null("title") });
    }
    let listed = (|| -> Result<ScannedFolder> {
        let subs: Vec<String> = list_dirs(dir)?.into_iter().filter(|n| !is_reserved(n)).collect();
        let mut children = Vec::new();
        if depth > 0 {
            for n in &subs {
                children.push(scan_entry(&join(dir, n), &format!("{path}/{n}"), depth - 1)?);
            }
        }
        Ok(ScannedFolder {
            name: name.clone(),
            dir: dir.to_string(),
            path: path.to_string(),
            node: node.clone(),
            files: own_file_names(dir)?.len(),
            folders: subs.len(),
            more: depth <= 0 && !subs.is_empty(),
            unreadable: false,
            external: false,
            children,
        })
    })();
    match listed {
        Ok(found) => Ok(found),
        // A folder that cannot be read is listed as such; an error of the tree's own data is not hidden.
        Err(error) if error.kind == "internal" => {
            Ok(ScannedFolder { name, dir: dir.to_string(), path: path.to_string(), node, files: 0, folders: 0, more: false, unreadable: true, external: false, children: Vec::new() })
        }
        Err(error) => Err(error),
    }
}

/// The folders under any folder, as candidates for nodes. Nothing is written. Reserved folders are left out,
/// exactly as the tree leaves them out. With `mounts`, those folders are listed too, as the top-level entries
/// they are in the tree.
pub fn scan_folder(folder: &str, depth: i64, mounts: &[String]) -> Result<ScanResult> {
    if !exists(folder) || !is_dir(folder) {
        return Err(Error::not_found(format!("No such folder: {folder}")));
    }
    let mut dirs: Vec<String> = list_dirs(folder)?.into_iter().filter(|name| !is_reserved(name)).map(|name| join(folder, &name)).collect();
    dirs.extend(mounts.iter().filter(|m| exists(m)).cloned());
    let mut children = Vec::new();
    for dir in &dirs {
        let mut entry = scan_entry(dir, basename(dir), depth - 1)?;
        entry.external = mounts.contains(dir);
        children.push(entry);
    }
    children.sort_by(|a, b| compare(&a.name, &b.name));
    Ok(ScanResult { folder: folder.to_string(), initialised: exists(&join(folder, MARKER)), children })
}

/// Makes a folder a node. A folder that was a node before and was released gets its old `node.json` back (the
/// same id, so references to it hold again; its status, tags and references too); the kind is the one asked for
/// now, the title is the folder's name.
pub fn enroll(cx: &Cx, dir: &str, kind: &str, implied: bool) -> Result<(NodeData, bool)> {
    let stamp = cx.now();
    let title = js_trim(&nfc(basename(dir))).to_string();
    let old = join(dir, RELEASED_FILE);
    let restored = exists(&old);
    let data = if restored {
        let mut data = NodeData(read_object(&old)?);
        data.set("kind", json!(if implied { "folder" } else { kind }));
        data.set("title", json!(title));
        data.set("updated", json!(stamp));
        data
    } else {
        let mut data = Object::new();
        data.insert("id".into(), json!(cx.new_id()));
        data.insert("kind".into(), json!(kind));
        data.insert("title".into(), json!(title));
        data.insert("tags".into(), json!([]));
        data.insert("created".into(), json!(stamp));
        data.insert("updated".into(), json!(stamp));
        data.insert("refs".into(), json!([]));
        NodeData(data)
    }
    .with_lists();
    write_json(&join(dir, NODE_FILE), &data.0)?;
    if restored {
        std::fs::remove_file(&old)?;
    }
    Ok((data, restored))
}

/// Takes a node and every node under it out of the tree. The folders and everything in them stay where they
/// are: each `node.json` is renamed, so adding the folder again brings the same node back.
pub fn release_node(tree: &Tree, node: NodeIx) -> Result<Vec<ReleasedNode>> {
    if tree.all[node].external {
        return Err(Error::usage(format!(
            "\"{}\" is a project collection whose folder is outside the root. Take it out of the tree with: {} top remove",
            tree.all[node].path,
            crate::brand::EXECUTABLE
        )));
    }
    let nodes = subtree(tree, node);
    for ix in nodes.iter().rev() {
        let dir = &tree.all[*ix].dir;
        std::fs::rename(join(dir, NODE_FILE), join(dir, RELEASED_FILE))?;
    }
    Ok(nodes.iter().map(|ix| ReleasedNode { id: tree.all[*ix].data.id().to_string(), path: tree.all[*ix].path.clone(), folder: tree.all[*ix].dir.clone() }).collect())
}

pub struct Adoption {
    /// Path from the root, joined with "/".
    pub path: String,
    pub kind: &'static str,
}

/// Turns existing folders under the root into nodes, in place: each gets a `node.json`, nothing is moved. The
/// folders between the root and a chosen one become `folder` nodes, because the tree is only read through nodes.
/// The root is set up if it was not.
pub fn adopt_folders(cx: &Cx, root: &str, chosen: &[Adoption]) -> Result<AdoptResult> {
    if !exists(root) || !is_dir(root) {
        return Err(Error::not_found(format!("The root folder does not exist: {root}")));
    }
    if chosen.is_empty() {
        return Err(Error::usage("Nothing to adopt: give --node <path>=<kind> at least once."));
    }
    let mounts = read_mounts(root)?;
    // A path that starts with the name of a top-level folder outside the root is inside that folder.
    let dir_of = |path: &str| -> String {
        let mut parts = path.split('/');
        let first = parts.next().unwrap_or("");
        let rest: Vec<&str> = parts.collect();
        match mounts.iter().find(|m| norm(basename(m)) == norm(first)) {
            Some(mount) => crate::paths::join_all(mount, &rest),
            None => crate::paths::join_all(root, &path.split('/').collect::<Vec<_>>()),
        }
    };
    // In the order given, as upstream's Map keeps it.
    let mut wanted: Vec<(String, &'static str)> = Vec::new();
    for Adoption { path, kind } in chosen {
        let segments: Vec<&str> = path.split('/').map(js_trim).filter(|s| !s.is_empty()).collect();
        if segments.is_empty() {
            return Err(Error::usage(format!("\"{path}\" is the root, not a folder under it.")));
        }
        if let Some(bad) = segments.iter().find(|s| **s == ".." || is_reserved(s)) {
            return Err(Error::usage(format!("\"{path}\": \"{bad}\" cannot be a node (names that start with \".\" or \"_\" are reserved).")));
        }
        let clean = segments.join("/");
        let dir = dir_of(&clean);
        if !exists(&dir) || !is_dir(&dir) {
            return Err(Error::not_found(format!("No such folder under the root: {clean}")));
        }
        match wanted.iter().find(|(p, _)| *p == clean) {
            Some((_, before)) if before != kind => return Err(Error::usage(format!("\"{clean}\" is given as both {before} and {kind}."))),
            Some(_) => {}
            None => wanted.push((clean, kind)),
        }
    }
    let mut result = AdoptResult { root: root.to_string(), initialised: init_root(cx, root)?.1, adopted: Vec::new(), already: Vec::new() };
    let mut make = |path: &str, kind: &str, implied: bool| -> Result<()> {
        let dir = dir_of(path);
        if exists(&join(&dir, NODE_FILE)) {
            if !implied {
                result.already.push(path.to_string());
            }
            return Ok(());
        }
        let (data, restored) = enroll(cx, &dir, kind, implied)?;
        result.adopted.push(Adopted { id: data.id().to_string(), path: path.to_string(), kind: data.kind().to_string(), title: data.title().to_string(), folder: dir, implied, restored });
        Ok(())
    };
    let mut paths: Vec<(String, &'static str)> = wanted.clone();
    paths.sort_by(|a, b| a.0.split('/').count().cmp(&b.0.split('/').count()).then_with(|| compare(&a.0, &b.0)));
    for (path, kind) in &paths {
        let segments: Vec<&str> = path.split('/').collect();
        for i in 1..segments.len() {
            let above = segments[..i].join("/");
            if !wanted.iter().any(|(p, _)| *p == above) {
                make(&above, "folder", true)?;
            }
        }
        make(path, kind, false)?;
    }
    Ok(result)
}

/// Brings the tree up to date with folders that were changed outside the tool, under one node or (with None) in
/// the whole tree. Nothing is moved or removed: it only writes `node.json` files.
pub fn refresh_nodes(cx: &Cx, tree: &Tree, start: Option<NodeIx>, dry_run: bool) -> Result<RefreshResult> {
    struct Run<'a> {
        cx: &'a Cx<'a>,
        result: RefreshResult,
        stamp: String,
        dry_run: bool,
    }

    impl Run<'_> {
        fn retitle(&mut self, dir: &str, path: &str) -> Result<NodeData> {
            let mut data = NodeData(read_object(&join(dir, NODE_FILE))?);
            let name = js_trim(&nfc(basename(dir))).to_string();
            if norm(&safe_name(data.title(), 80)) != norm(&name) {
                self.result.retitled.push(Retitled { id: data.id().to_string(), path: path.to_string(), from: data.title().to_string(), to: name.clone() });
                data.set("title", json!(name));
                if !self.dry_run {
                    let mut written = data.clone();
                    written.set("updated", json!(self.stamp));
                    write_json(&join(dir, NODE_FILE), &written.0)?;
                }
            }
            Ok(data)
        }

        /// Reads the folders under `dir`; true when a node is among them at any depth.
        fn walk(&mut self, dir: &str, path: &str, since: &str, hidden: bool) -> Result<bool> {
            let mut found = false;
            let names: Vec<String> = match list_dirs(dir) {
                Ok(names) => names.into_iter().filter(|n| !is_reserved(n)).collect(),
                Err(_) => return Ok(false),
            };
            for name in names {
                let sub = join(dir, &name);
                let sub_path = if path.is_empty() { name.clone() } else { format!("{path}/{name}") };
                if exists(&join(&sub, NODE_FILE)) {
                    let data = self.retitle(&sub, &sub_path)?;
                    if hidden {
                        self.result.reconnected.push(Reconnected {
                            id: data.id().to_string(),
                            path: sub_path.clone(),
                            kind: data.kind().to_string(),
                            title: data.title().to_string(),
                            folder: sub.clone(),
                        });
                    }
                    self.walk(&sub, &sub_path, since, false)?;
                    found = true;
                    continue;
                }
                let mark = self.result.plain.len();
                if self.walk(&sub, &sub_path, since, true)? {
                    self.result.folders.push(RefreshFolder { path: sub_path, folder: sub.clone() });
                    if !self.dry_run {
                        enroll(self.cx, &sub, "folder", true)?;
                    }
                    found = true;
                } else {
                    // Only the topmost of nested plain folders is listed.
                    self.result.plain.truncate(mark);
                    let born = std::fs::metadata(&sub)?.created().map(crate::ports::iso_of).unwrap_or_default();
                    self.result.plain.push(PlainFolder { path: sub_path, folder: sub, new: born.as_str() > since });
                }
            }
            Ok(found)
        }

        fn one(&mut self, node: &TreeNode) -> Result<()> {
            self.retitle(&node.dir, &node.path)?;
            let since = match node.data.0.get("refreshed").and_then(Value::as_str) {
                Some(refreshed) => refreshed.to_string(),
                None => node.data.0.get("created").and_then(Value::as_str).unwrap_or("").to_string(),
            };
            self.walk(&node.dir, &node.path, &since, false)?;
            if !self.dry_run {
                let mut data = read_object(&join(&node.dir, NODE_FILE))?;
                data.insert("refreshed".to_string(), json!(self.stamp));
                write_json(&join(&node.dir, NODE_FILE), &data)?;
            }
            Ok(())
        }
    }

    let mut run = Run { cx, result: RefreshResult::default(), stamp: cx.now(), dry_run };
    match start {
        Some(ix) => run.one(&tree.all[ix])?,
        None => {
            // The root's own folders that are not nodes may hold nodes too; the top-level nodes are done one by one.
            let root_created = read_object(&join(&tree.root, MARKER))?.get("created").and_then(Value::as_str).unwrap_or("").to_string();
            for name in list_dirs(&tree.root)?.into_iter().filter(|n| !is_reserved(n)) {
                let sub = join(&tree.root, &name);
                if tree.children.iter().any(|ix| tree.all[*ix].dir == sub) {
                    continue;
                }
                let mark = run.result.plain.len();
                if run.walk(&sub, &name, &root_created, true)? {
                    run.result.folders.push(RefreshFolder { path: name, folder: sub.clone() });
                    if !dry_run {
                        enroll(cx, &sub, "folder", true)?;
                    }
                } else {
                    run.result.plain.truncate(mark);
                    run.result.plain.push(PlainFolder { path: name, folder: sub, new: false });
                }
            }
            for ix in &tree.children {
                run.one(&tree.all[*ix])?;
            }
        }
    }
    Ok(run.result)
}
