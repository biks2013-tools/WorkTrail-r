//! What the sheet "Which folders are in the tree" decides, without a window: the folders a scan found, the ones
//! the user ticked to become nodes, and the nodes they unticked to leave the tree. A port of the Swift app's
//! `ScanModel` (AdoptSheet.swift). Nothing here reads a disk: the scans are given to it.

use std::collections::{BTreeMap, BTreeSet};

use crate::models::{NodeKind, ScannedFolder, ScannedNode};

/// A folder of the scan, with its path from the tree's folder.
#[derive(Debug, Clone, PartialEq)]
pub struct ScanEntry {
    pub dir: String,
    pub path: String,
    pub name: String,
    pub node: Option<ScannedNode>,
    pub files: i64,
    pub folders: i64,
    pub unreadable: bool,
    /// A project collection whose folder is outside the tree's own.
    pub external: bool,
    /// The subfolders are not read yet.
    pub more: bool,
    pub children: Vec<ScanEntry>,
}

impl ScanEntry {
    /// `prefix` is the tree's path of the folder that was scanned ("" for the tree's own folder).
    pub fn of(folder: &ScannedFolder, prefix: &str) -> ScanEntry {
        ScanEntry {
            path: if prefix.is_empty() { folder.path.clone() } else { format!("{prefix}/{}", folder.path) },
            dir: folder.dir.clone(),
            name: folder.name.clone(),
            node: folder.node.clone(),
            files: folder.files,
            folders: folder.folders,
            unreadable: folder.unreadable,
            external: folder.external == Some(true),
            more: folder.more,
            children: folder.children.iter().map(|child| ScanEntry::of(child, prefix)).collect(),
        }
    }
}

/// A row of the list: a folder and how deep it is shown.
#[derive(Debug, Clone, PartialEq)]
pub struct ScanRow {
    pub entry: ScanEntry,
    pub depth: usize,
}

fn is_under(path: &str, above: &str) -> bool {
    path.strip_prefix(above).is_some_and(|rest| rest.starts_with('/'))
}

fn node_paths(items: &[ScanEntry], out: &mut Vec<String>) {
    for item in items {
        if item.node.is_some() {
            out.push(item.path.clone());
        }
        node_paths(&item.children, out);
    }
}

/// The folders under the tree's folder and which of them the user wants as nodes.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ScanModel {
    pub entries: Vec<ScanEntry>,
    pub expanded: BTreeSet<String>,
    /// Folders ticked to become nodes, each with its kind.
    pub chosen: BTreeMap<String, NodeKind>,
    /// Nodes of the tree that were unticked: they leave the tree, with every node under them.
    pub released: BTreeSet<String>,
    pub loaded: bool,
    pub problem: Option<String>,
}

impl ScanModel {
    /// How many levels one reading takes; deeper ones are read when a folder is opened.
    pub const DEPTH: usize = 3;

    /// The first reading: the folders of the whole tree, or those under a node (`prefix` is its path).
    pub fn load(&mut self, scanned: Result<&[ScannedFolder], String>, prefix: &str) {
        match scanned {
            Ok(children) => {
                self.entries = children.iter().map(|child| ScanEntry::of(child, prefix)).collect();
                self.problem = None;
            }
            Err(problem) => self.problem = Some(problem),
        }
        self.loaded = true;
    }

    pub fn rows(&self) -> Vec<ScanRow> {
        fn walk(model: &ScanModel, items: &[ScanEntry], depth: usize, out: &mut Vec<ScanRow>) {
            for item in items {
                out.push(ScanRow { entry: item.clone(), depth });
                if model.expanded.contains(&item.path) {
                    walk(model, &item.children, depth + 1, out);
                }
            }
        }
        let mut out = Vec::new();
        walk(self, &self.entries, 0, &mut out);
        out
    }

    pub fn find(&self, path: &str) -> Option<&ScanEntry> {
        fn find<'a>(path: &str, items: &'a [ScanEntry]) -> Option<&'a ScanEntry> {
            for item in items {
                if item.path == path {
                    return Some(item);
                }
                if is_under(path, &item.path)
                    && let Some(found) = find(path, &item.children)
                {
                    return Some(found);
                }
            }
            None
        }
        find(path, &self.entries)
    }

    /// Ticks or unticks a row. A node that is unticked takes the nodes under it along; a row that is ticked keeps
    /// the nodes above it, because the tree reaches a node only through nodes. A folder that cannot be read is
    /// never ticked.
    pub fn set(&mut self, path: &str, on: bool) {
        let Some(entry) = self.find(path).cloned() else { return };
        if on {
            if entry.node.is_some() {
                self.released.remove(&entry.path);
            } else if !entry.unreadable {
                self.chosen.insert(entry.path.clone(), NodeKind::Project);
            }
            self.released.retain(|above| !is_under(&entry.path, above));
        } else if entry.node.is_some() {
            self.released.insert(entry.path.clone());
            let mut under = Vec::new();
            node_paths(&entry.children, &mut under);
            self.released.extend(under);
            self.chosen.retain(|chosen, _| !is_under(chosen, &entry.path));
        } else {
            self.chosen.remove(&entry.path);
        }
    }

    /// The kind a ticked folder becomes; nothing for one that is not ticked.
    pub fn set_kind(&mut self, path: &str, kind: NodeKind) {
        if let Some(chosen) = self.chosen.get_mut(path) {
            *chosen = kind;
        }
    }

    pub fn is_on(&self, entry: &ScanEntry) -> bool {
        if entry.node.is_some() { !self.released.contains(&entry.path) } else { self.chosen.contains_key(&entry.path) }
    }

    /// The unticked nodes that have no unticked node above them: releasing these releases the rest.
    pub fn released_tops(&self) -> Vec<&ScanEntry> {
        self.released.iter().filter(|path| !self.released.iter().any(|above| is_under(path, above))).filter_map(|path| self.find(path)).collect()
    }

    /// A folder that is not chosen but lies above a chosen one: it becomes a `folder` node.
    pub fn is_implied(&self, entry: &ScanEntry) -> bool {
        entry.node.is_none() && !self.chosen.contains_key(&entry.path) && self.chosen.keys().any(|chosen| is_under(chosen, &entry.path))
    }

    pub fn implied_count(&self) -> usize {
        let mut paths = BTreeSet::new();
        for path in self.chosen.keys() {
            let mut parts: Vec<&str> = path.split('/').collect();
            parts.pop();
            while !parts.is_empty() {
                paths.insert(parts.join("/"));
                parts.pop();
            }
        }
        paths.iter().filter(|path| !self.chosen.contains_key(*path) && self.find(path).is_none_or(|entry| entry.node.is_none())).count()
    }

    /// The subfolders of a folder, read when it was opened: they take the place of what was not read.
    pub fn graft(&mut self, path: &str, scanned: &[ScannedFolder]) {
        fn graft(children: &[ScanEntry], path: &str, items: &mut [ScanEntry]) {
            for item in items {
                if item.path == path {
                    item.children = children.to_vec();
                    item.more = false;
                } else if is_under(path, &item.path) {
                    graft(children, path, &mut item.children);
                }
            }
        }
        // The scan of one folder names what it finds from that folder; the tree's path goes in front.
        let children: Vec<ScanEntry> = scanned.iter().map(|child| ScanEntry::of(child, path)).collect();
        graft(&children, path, &mut self.entries);
    }

    /// Opens or closes a folder. True when its subfolders must be read first (`graft` gives them).
    pub fn toggle(&mut self, path: &str) -> bool {
        if self.expanded.remove(path) {
            return false;
        }
        self.expanded.insert(path.to_string());
        self.find(path).is_some_and(|entry| entry.more)
    }

    /// Marks every subfolder of a folder (or, with none, every folder at the top) that is not a node yet and can
    /// be read; with no kind, takes their marks away.
    pub fn mark(&mut self, children_of: Option<&str>, kind: Option<NodeKind>) {
        if let Some(path) = children_of {
            self.expanded.insert(path.to_string());
        }
        let paths: Vec<String> = match children_of {
            Some(path) => self.find(path).map(|entry| entry.children.as_slice()).unwrap_or_default(),
            None => self.entries.as_slice(),
        }
        .iter()
        .filter(|child| child.node.is_none() && !child.unreadable)
        .map(|child| child.path.clone())
        .collect();
        for path in paths {
            match kind {
                Some(kind) => {
                    self.chosen.insert(path, kind);
                }
                None => {
                    self.chosen.remove(&path);
                }
            }
        }
    }

    /// Every mark and every untick is taken back.
    pub fn clear(&mut self) {
        self.chosen.clear();
        self.released.clear();
    }

    pub fn can_act(&self) -> bool {
        !self.chosen.is_empty() || !self.released.is_empty()
    }

    /// The button's words: nodes that leave make it a change of the tree, not only an addition.
    pub fn action(&self) -> &'static str {
        if self.released.is_empty() { "Add to Tree" } else { "Apply" }
    }

    /// What `Workspace::apply_folders` takes: the folders that become nodes, by path, and the nodes that leave
    /// (the id and whether the folder is outside the tree's).
    #[allow(clippy::type_complexity)]
    pub fn decided(&self) -> (Vec<(String, NodeKind)>, Vec<(String, bool)>) {
        let add = self.chosen.iter().map(|(path, kind)| (path.clone(), *kind)).collect();
        let release = self.released_tops().into_iter().filter_map(|entry| entry.node.as_ref().map(|node| (node.id.clone(), entry.external))).collect();
        (add, release)
    }

    pub fn summary(&self) -> String {
        let (count, leaving) = (self.chosen.len(), self.released.len());
        if count == 0 && leaving == 0 {
            return "Tick the folders that are cases; untick what should leave the tree. Nothing is moved or deleted.".to_string();
        }
        let implied = self.implied_count();
        let mut parts = Vec::new();
        if count > 0 {
            parts.push(format!("{count} folder(s) become nodes{}", if implied > 0 { format!(", and {implied} above them become folders of the tree") } else { String::new() }));
        }
        if leaving > 0 {
            parts.push(format!("{leaving} node(s) leave the tree; their folders, files, notes and emails stay, and ticking them again brings them back"));
        }
        format!("{}.", parts.join(". "))
    }

    /// What a row says about its folder, beside its name.
    pub fn state(&self, entry: &ScanEntry) -> Option<String> {
        if let Some(node) = &entry.node {
            return Some(if self.released.contains(&entry.path) {
                if entry.external { "Leaves the tree · the folder stays where it is".to_string() } else { "Leaves the tree · the folder stays".to_string() }
            } else {
                format!("In the tree · {}{}", node.kind.label(), if entry.external { format!(" · {}", entry.dir) } else { String::new() })
            });
        }
        if entry.unreadable {
            return Some("Cannot be read".to_string());
        }
        self.is_implied(entry).then(|| "Becomes a folder of the tree".to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(path: &str, node: Option<&str>, children: Vec<ScannedFolder>) -> ScannedFolder {
        serde_json::from_value(serde_json::json!({
            "name": path.rsplit('/').next().unwrap(), "dir": format!("/tree/{path}"), "path": path,
            "node": node.map(|id| serde_json::json!({ "id": id, "kind": "project", "title": id })),
            "files": 0, "folders": children.len(), "more": false, "unreadable": path.ends_with("locked"), "external": false,
            "children": [],
        }))
        .map(|mut one: ScannedFolder| {
            one.children = children;
            one
        })
        .unwrap()
    }

    fn model() -> ScanModel {
        let scanned = vec![
            folder("A", Some("a"), vec![folder("A/One", Some("one"), vec![folder("A/One/Deep", None, vec![])]), folder("A/Two", None, vec![])]),
            folder("B", None, vec![folder("B/Inner", None, vec![folder("B/Inner/Leaf", None, vec![])])]),
            folder("locked", None, vec![]),
        ];
        let mut model = ScanModel::default();
        model.load(Ok(&scanned), "");
        model
    }

    #[test]
    fn a_ticked_folder_becomes_a_project_and_the_folders_above_it_folders_of_the_tree() {
        let mut model = model();
        model.set("B/Inner/Leaf", true);
        assert_eq!(model.chosen.get("B/Inner/Leaf"), Some(&NodeKind::Project));
        assert_eq!(model.implied_count(), 2);
        assert!(model.is_implied(model.find("B").unwrap()));
        assert_eq!(model.state(model.find("B/Inner").unwrap()).as_deref(), Some("Becomes a folder of the tree"));
        assert_eq!(model.summary(), "1 folder(s) become nodes, and 2 above them become folders of the tree.");
        model.set_kind("B/Inner/Leaf", NodeKind::Topic);
        assert_eq!(model.decided(), (vec![("B/Inner/Leaf".to_string(), NodeKind::Topic)], vec![]));
        assert_eq!(model.action(), "Add to Tree");
        // A folder that cannot be read is never ticked.
        model.set("locked", true);
        assert_eq!(model.chosen.len(), 1);
    }

    #[test]
    fn an_unticked_node_takes_the_nodes_and_the_marks_under_it_and_only_the_top_one_is_released() {
        let mut model = model();
        model.set("A/One/Deep", true);
        model.set("A", false);
        assert!(model.chosen.is_empty());
        assert_eq!(model.released.iter().cloned().collect::<Vec<_>>(), ["A", "A/One"]);
        assert_eq!(model.decided(), (vec![], vec![("a".to_string(), false)]));
        assert_eq!(model.action(), "Apply");
        assert_eq!(model.state(model.find("A").unwrap()).as_deref(), Some("Leaves the tree · the folder stays"));
        // Ticking a node under it again keeps the nodes above it.
        model.set("A/One", true);
        assert!(model.released.is_empty() && !model.can_act());
    }

    #[test]
    fn the_rows_follow_what_is_open_and_a_folder_read_later_is_grafted_under_its_path() {
        let mut model = model();
        assert_eq!(model.rows().len(), 3);
        assert!(!model.toggle("B"));
        assert_eq!(model.rows().iter().map(|row| (row.entry.path.clone(), row.depth)).collect::<Vec<_>>(), [("A".to_string(), 0), ("B".to_string(), 0), ("B/Inner".to_string(), 1), ("locked".to_string(), 0)]);
        // A scan of one folder names what it finds from that folder.
        model.graft("B/Inner", &[folder("New", None, vec![])]);
        assert_eq!(model.find("B/Inner/New").map(|entry| entry.name.as_str()), Some("New"));
        model.mark(None, Some(NodeKind::Folder));
        assert_eq!(model.chosen.keys().cloned().collect::<Vec<_>>(), ["B"]);
        model.mark(Some("B/Inner"), Some(NodeKind::Topic));
        assert_eq!(model.chosen.get("B/Inner/New"), Some(&NodeKind::Topic));
        model.clear();
        assert!(!model.can_act());
    }
}
