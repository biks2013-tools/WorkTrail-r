//! Port of the parts of app/Sources/worktree-app/AppModel.swift that decide what the Project Explorer shows and
//! where a node goes among the nodes beside it: the rows, the selection's steps, the arrow keys, a dragged row.
//! Pure functions over the tree as `tree --json` gave it; nothing here runs a command.

use crate::models::TreeItem;
use std::collections::BTreeSet;

/// A row of the Project Explorer: a node, or the "History" header under a node (or at the top level) that has
/// archived nodes.
#[derive(Debug, Clone, PartialEq)]
pub struct VisibleRow {
    pub item: Option<TreeItem>,
    pub depth: usize,
    /// For a History header: the id of the node it is under ("" at the top level) and how many nodes it holds.
    pub history_of: Option<String>,
    pub count: usize,
}

impl VisibleRow {
    pub fn id(&self) -> String {
        match &self.item {
            Some(item) => item.id.clone(),
            None => format!("history:{}", self.history_of.as_deref().unwrap_or("")),
        }
    }
}

/// What the rows depend on beside the tree.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Shown {
    /// The closed nodes.
    pub collapsed: BTreeSet<String>,
    /// The nodes whose History is open ("" is the top level). Closed unless opened.
    pub history_open: BTreeSet<String>,
    pub show_hidden: bool,
}

/// The rows in the order the list shows them.
pub fn visible_rows(roots: &[TreeItem], shown: &Shown) -> Vec<VisibleRow> {
    fn walk(items: &[TreeItem], depth: usize, parent: &str, shown: &Shown, rows: &mut Vec<VisibleRow>) {
        let seen: Vec<&TreeItem> = items.iter().filter(|item| shown.show_hidden || !item.is_hidden()).collect();
        for item in seen.iter().filter(|item| !item.is_archived()) {
            rows.push(VisibleRow { item: Some((*item).clone()), depth, history_of: None, count: 0 });
            if !shown.collapsed.contains(&item.id) {
                walk(&item.children, depth + 1, &item.id, shown, rows);
            }
        }
        // What is no longer worked on comes last, under one header that is closed unless the user opened it.
        let old: Vec<&&TreeItem> = seen.iter().filter(|item| item.is_archived()).collect();
        if old.is_empty() {
            return;
        }
        rows.push(VisibleRow { item: None, depth, history_of: Some(parent.to_string()), count: old.len() });
        if !shown.history_open.contains(parent) {
            return;
        }
        for item in old {
            rows.push(VisibleRow { item: Some((**item).clone()), depth: depth + 1, history_of: None, count: 0 });
            if !shown.collapsed.contains(&item.id) {
                walk(&item.children, depth + 2, &item.id, shown, rows);
            }
        }
    }
    let mut rows = Vec::new();
    walk(roots, 0, "", shown, &mut rows);
    rows
}

/// Every node of the tree, each before the nodes under it.
pub fn all_nodes(roots: &[TreeItem]) -> Vec<TreeItem> {
    roots.iter().flat_map(TreeItem::flattened).collect()
}

/// The node with this id, wherever it is.
pub fn find<'a>(roots: &'a [TreeItem], id: &str) -> Option<&'a TreeItem> {
    for item in roots {
        if item.id == id {
            return Some(item);
        }
        if let Some(found) = find(&item.children, id) {
            return Some(found);
        }
    }
    None
}

/// The id of the node at `path` in the tree as listed.
pub fn node_id(roots: &[TreeItem], path: &str) -> Option<String> {
    for item in roots {
        if item.path == path {
            return Some(item.id.clone());
        }
        if let Some(id) = node_id(&item.children, path) {
            return Some(id);
        }
    }
    None
}

/// The node before or after the selected one among the rows shown (the menu's Previous / Next Node): the new
/// selection, or none when it stays.
pub fn step(rows: &[VisibleRow], selection: Option<&str>, by: i64) -> Option<String> {
    let ids: Vec<&str> = rows.iter().filter_map(|row| row.item.as_ref().map(|item| item.id.as_str())).collect();
    if ids.is_empty() {
        return None;
    }
    let Some(at) = selection.and_then(|selection| ids.iter().position(|id| *id == selection)) else {
        return Some(if by > 0 { ids[0] } else { ids[ids.len() - 1] }.to_string());
    };
    let next = at as i64 + by;
    (next >= 0 && (next as usize) < ids.len()).then(|| ids[next as usize].to_string())
}

/// What an arrow key on the selected row does.
#[derive(Debug, Clone, PartialEq)]
pub enum Arrow {
    /// Nothing: the key is not taken.
    Nothing,
    Close(String),
    Open(String),
    /// Left on a closed node or a leaf: the node above it is selected.
    Select(String),
}

pub fn arrow(roots: &[TreeItem], collapsed: &BTreeSet<String>, selection: Option<&str>, left: bool) -> Arrow {
    let Some(item) = selection.and_then(|id| find(roots, id)) else { return Arrow::Nothing };
    let is_open = !item.children.is_empty() && !collapsed.contains(&item.id);
    if left {
        if is_open {
            return Arrow::Close(item.id.clone());
        }
        return match family(roots, &item.id) {
            Some(Family { parent: Some(parent), .. }) => Arrow::Select(parent.id.clone()),
            _ => Arrow::Nothing,
        };
    }
    if item.children.is_empty() || is_open { Arrow::Nothing } else { Arrow::Open(item.id.clone()) }
}

/// The nodes above `id` that must be open for it to show (`reveal` opens them and selects it).
pub fn above(roots: &[TreeItem], id: &str) -> Vec<String> {
    fn open(items: &[TreeItem], id: &str, out: &mut Vec<String>) -> bool {
        for item in items {
            if item.id == id {
                return true;
            }
            if open(&item.children, id, out) {
                out.push(item.id.clone());
                return true;
            }
        }
        false
    }
    let mut out = Vec::new();
    open(roots, id, &mut out);
    out
}

/// The node above a node (none: the top level) and the nodes beside it, in the order the tree gives them.
#[derive(Debug, Clone, PartialEq)]
pub struct Family<'a> {
    pub parent: Option<&'a TreeItem>,
    pub siblings: &'a [TreeItem],
}

pub fn family<'a>(roots: &'a [TreeItem], id: &str) -> Option<Family<'a>> {
    if roots.iter().any(|item| item.id == id) {
        return Some(Family { parent: None, siblings: roots });
    }
    fn find<'a>(items: &'a [TreeItem], id: &str) -> Option<Family<'a>> {
        for item in items {
            if item.children.iter().any(|child| child.id == id) {
                return Some(Family { parent: Some(item), siblings: &item.children });
            }
            if let Some(found) = find(&item.children, id) {
                return Some(found);
            }
        }
        None
    }
    find(roots, id)
}

/// The nodes that stand beside `item` in the list: of the same node, in History or not as it is, hidden ones only
/// when shown.
fn beside<'a>(item: &TreeItem, siblings: &'a [TreeItem], show_hidden: bool) -> Vec<&'a TreeItem> {
    siblings.iter().filter(|one| one.id == item.id || (one.is_archived() == item.is_archived() && (show_hidden || !one.is_hidden()))).collect()
}

/// Whether `item` has a node above it (-1) or below it (+1) to change places with.
pub fn can_move(roots: &[TreeItem], item: &TreeItem, by: i64, show_hidden: bool) -> bool {
    moved(roots, item, by, show_hidden).is_some()
}

/// A new order of the nodes under one node: what `node order` is asked (`parent` none: the top level).
#[derive(Debug, Clone, PartialEq)]
pub struct Order {
    pub parent: Option<String>,
    pub ids: Vec<String>,
}

impl Order {
    /// The arguments of the command.
    pub fn arguments(&self) -> Vec<String> {
        let mut out = vec!["node".to_string(), "order".to_string(), self.parent.as_ref().map_or_else(|| "/".to_string(), |id| format!("@{id}"))];
        out.extend(self.ids.iter().map(|id| format!("@{id}")));
        out
    }
}

fn order(family: &Family, moving: &str, target: &str, after: bool) -> Option<Order> {
    let mut ids: Vec<String> = family.siblings.iter().map(|one| one.id.clone()).filter(|id| id != moving).collect();
    let at = ids.iter().position(|id| id == target)?;
    ids.insert(if after { at + 1 } else { at }, moving.to_string());
    Some(Order { parent: family.parent.map(|parent| parent.id.clone()), ids })
}

/// `item` one place up or down among the nodes beside it. Only the order lists show; nothing moves on disk.
pub fn moved(roots: &[TreeItem], item: &TreeItem, by: i64, show_hidden: bool) -> Option<Order> {
    let family = family(roots, &item.id)?;
    let shown = beside(item, family.siblings, show_hidden);
    let at = shown.iter().position(|one| one.id == item.id)? as i64 + by;
    if at < 0 || at as usize >= shown.len() {
        return None;
    }
    order(&family, &item.id, &shown[at as usize].id, by > 0)
}

/// A row of the list was dragged to another place (`from`: its row, `to`: the row it was dropped before, as the
/// list counts them). The node takes that place among the nodes beside it; a drop outside the stretch of its own
/// parent changes nothing (moving to another node is "Move…"), and so does a drop where it already is.
pub fn dragged(roots: &[TreeItem], shown: &Shown, from: usize, to: usize) -> Option<Order> {
    let rows = visible_rows(roots, shown);
    let item = rows.get(from)?.item.as_ref()?;
    let family = family(roots, &item.id)?;
    let places: Vec<(usize, &str)> = beside(item, family.siblings, shown.show_hidden)
        .into_iter()
        .filter_map(|one| rows.iter().position(|row| row.item.as_ref().is_some_and(|item| item.id == one.id)).map(|index| (index, one.id.as_str())))
        .collect();
    let (first, last) = (places.first()?, places.last()?);
    // The stretch ends after the rows under the last of them.
    let mut end = last.0 + 1;
    while end < rows.len() && rows[end].depth > rows[last.0].depth {
        end += 1;
    }
    if to < first.0 || to > end {
        return None;
    }
    let others: Vec<&(usize, &str)> = places.iter().filter(|place| place.1 != item.id).collect();
    let own = places.iter().position(|place| place.1 == item.id).unwrap_or(0);
    if let Some(target) = others.iter().find(|place| place.0 >= to) {
        // Dropped where it already is: nothing to keep.
        if places.get(own + 1).is_some_and(|next| next.1 == target.1) {
            return None;
        }
        order(&family, &item.id, target.1, false)
    } else if let Some(tail) = others.last().filter(|_| own != places.len() - 1) {
        order(&family, &item.id, tail.1, true)
    } else {
        None
    }
}

/// Whether `selection` is `item` or a node under it: what is selected would stay on screen with no row for it.
pub fn holds(item: &TreeItem, selection: &str) -> bool {
    item.id == selection || item.children.iter().any(|child| holds(child, selection))
}
