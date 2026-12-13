//! What the Project Explorer shows and where a node goes among the nodes beside it (upstream: `AppModel`'s
//! `visibleRows`, `selectNode`, `arrow`, `reveal`, `family`, `canMove`, `move(by:)`, `moveRow`).

use serde_json::json;
use std::collections::BTreeSet;
use worktrail_view::explorer::*;
use worktrail_view::models::TreeItem;

fn node(id: &str, marks: &str, children: Vec<TreeItem>) -> TreeItem {
    let mut value = json!({ "id": id, "path": id, "kind": "project", "title": id.to_uppercase(), "tags": [], "meetings": 0, "emails": 0, "documents": 0, "references": 0, "children": [] });
    if marks.contains('h') {
        value["hidden"] = json!(true);
    }
    if marks.contains('a') {
        value["archived"] = json!(true);
    }
    let mut item: TreeItem = serde_json::from_value(value).unwrap();
    item.children = children;
    item
}

/// a(a1, a2 hidden, a3 archived(a3x), a4), b, c archived, d hidden.
fn tree() -> Vec<TreeItem> {
    vec![node("a", "", vec![node("a1", "", vec![]), node("a2", "h", vec![]), node("a3", "a", vec![node("a3x", "", vec![])]), node("a4", "", vec![])]), node("b", "", vec![]), node("c", "a", vec![]), node("d", "h", vec![])]
}

fn set(ids: &[&str]) -> BTreeSet<String> {
    ids.iter().map(|id| id.to_string()).collect()
}

fn ids(rows: &[VisibleRow]) -> Vec<String> {
    rows.iter().map(|row| format!("{}{}", "  ".repeat(row.depth), row.id())).collect()
}

#[test]
fn hidden_nodes_are_left_out_and_history_comes_last_under_its_header() {
    let roots = tree();
    let rows = visible_rows(&roots, &Shown::default());
    assert_eq!(ids(&rows), ["a", "  a1", "  a4", "  history:a", "b", "history:"]);
    let header = &rows[3];
    assert_eq!((header.item.is_none(), header.history_of.as_deref(), header.count), (true, Some("a"), 1));

    // Open histories show their nodes one step in, with what is under them.
    let open = Shown { history_open: set(&["", "a"]), ..Shown::default() };
    assert_eq!(ids(&visible_rows(&roots, &open)), ["a", "  a1", "  a4", "  history:a", "    a3", "      a3x", "b", "history:", "  c"]);

    // Hidden ones are shown too when asked; a closed node hides what is under it, its History as well.
    let all = Shown { show_hidden: true, ..Shown::default() };
    assert_eq!(ids(&visible_rows(&roots, &all)), ["a", "  a1", "  a2", "  a4", "  history:a", "b", "d", "history:"]);
    let closed = Shown { collapsed: set(&["a"]), ..Shown::default() };
    assert_eq!(ids(&visible_rows(&roots, &closed)), ["a", "b", "history:"]);
    assert!(visible_rows(&[], &Shown::default()).is_empty());
}

#[test]
fn the_selection_steps_over_the_rows_shown_and_stops_at_the_ends() {
    let roots = tree();
    let rows = visible_rows(&roots, &Shown::default());
    assert_eq!(step(&rows, Some("a1"), 1).as_deref(), Some("a4"));
    // The History header is no node: the step goes over it.
    assert_eq!(step(&rows, Some("a4"), 1).as_deref(), Some("b"));
    assert_eq!(step(&rows, Some("b"), 1), None);
    assert_eq!(step(&rows, Some("a"), -1), None);
    // Nothing selected, or a node that is not shown: the first going down, the last going up.
    assert_eq!(step(&rows, None, 1).as_deref(), Some("a"));
    assert_eq!(step(&rows, Some("a2"), -1).as_deref(), Some("b"));
    assert_eq!(step(&[], None, 1), None);
}

#[test]
fn the_arrow_keys_close_open_and_go_to_the_node_above() {
    let roots = tree();
    let none = BTreeSet::new();
    assert_eq!(arrow(&roots, &none, Some("a"), true), Arrow::Close("a".into()));
    assert_eq!(arrow(&roots, &set(&["a"]), Some("a"), true), Arrow::Nothing);
    assert_eq!(arrow(&roots, &set(&["a"]), Some("a"), false), Arrow::Open("a".into()));
    assert_eq!(arrow(&roots, &none, Some("a"), false), Arrow::Nothing);
    assert_eq!(arrow(&roots, &none, Some("a1"), true), Arrow::Select("a".into()));
    assert_eq!(arrow(&roots, &none, Some("a1"), false), Arrow::Nothing);
    assert_eq!(arrow(&roots, &none, Some("b"), true), Arrow::Nothing);
    assert_eq!(arrow(&roots, &none, None, true), Arrow::Nothing);
    assert_eq!(arrow(&roots, &none, Some("nowhere"), false), Arrow::Nothing);
}

#[test]
fn a_node_is_found_with_the_nodes_above_and_beside_it() {
    let roots = tree();
    assert_eq!(above(&roots, "a3x"), ["a3", "a"]);
    assert!(above(&roots, "b").is_empty());
    assert!(above(&roots, "nowhere").is_empty());
    assert_eq!(node_id(&roots, "a3x").as_deref(), Some("a3x"));
    assert_eq!(node_id(&roots, "x/y"), None);
    let top = family(&roots, "b").unwrap();
    assert!(top.parent.is_none() && top.siblings.len() == 4);
    let inner = family(&roots, "a3x").unwrap();
    assert_eq!(inner.parent.map(|parent| parent.id.as_str()), Some("a3"));
    assert!(family(&roots, "nowhere").is_none());
    assert_eq!(all_nodes(&roots).len(), 9);
    assert!(holds(&roots[0], "a3x") && holds(&roots[0], "a") && !holds(&roots[0], "b"));
}

#[test]
fn a_node_changes_places_only_with_the_nodes_shown_beside_it() {
    let roots = tree();
    let a = &roots[0];
    let (a1, a4, a3) = (&a.children[0], &a.children[3], &a.children[2]);
    // a1 and a4 stand beside each other: a2 is hidden and a3 is in History.
    assert!(can_move(&roots, a1, 1, false) && !can_move(&roots, a1, -1, false));
    assert!(can_move(&roots, a4, -1, false) && !can_move(&roots, a4, 1, false));
    // The order names every node under the parent, the ones not shown too, each kept where it was.
    let down = moved(&roots, a1, 1, false).unwrap();
    assert_eq!((down.parent.as_deref(), down.ids.join(" ")), (Some("a"), "a2 a3 a4 a1".to_string()));
    assert_eq!(down.arguments(), ["node", "order", "@a", "@a2", "@a3", "@a4", "@a1"]);
    let up = moved(&roots, a4, -1, false).unwrap();
    assert_eq!(up.ids.join(" "), "a4 a1 a2 a3");
    // With hidden ones shown a2 is the neighbour.
    assert_eq!(moved(&roots, a1, 1, true).unwrap().ids.join(" "), "a2 a1 a3 a4");
    // A node in History has only the other nodes in History beside it.
    assert!(!can_move(&roots, a3, 1, false) && !can_move(&roots, a3, -1, false));
    // The top level: the parent is "/".
    let top = moved(&roots, &roots[0], 1, false).unwrap();
    assert_eq!(top.arguments(), ["node", "order", "/", "@b", "@a", "@c", "@d"]);
    assert!(moved(&roots, &node("stray", "", vec![]), 1, false).is_none());
}

#[test]
fn a_dragged_row_takes_its_place_among_the_nodes_beside_it_or_nothing_changes() {
    // p(x, y(y1), z), q
    let roots = vec![node("p", "", vec![node("x", "", vec![]), node("y", "", vec![node("y1", "", vec![])]), node("z", "", vec![])]), node("q", "", vec![])];
    let shown = Shown::default();
    // Rows: 0 p, 1 x, 2 y, 3 y1, 4 z, 5 q.
    assert_eq!(ids(&visible_rows(&roots, &shown)), ["p", "  x", "  y", "    y1", "  z", "q"]);
    // x dropped before z: after y.
    assert_eq!(dragged(&roots, &shown, 1, 4).unwrap().ids.join(" "), "y x z");
    // x dropped at the end of the stretch (before q's row): last.
    assert_eq!(dragged(&roots, &shown, 1, 5).unwrap().ids.join(" "), "y z x");
    // z dropped before x: first.
    assert_eq!(dragged(&roots, &shown, 4, 1).unwrap().ids.join(" "), "z x y");
    // Dropped where it already is (before its own row, or before the next one): nothing.
    assert_eq!(dragged(&roots, &shown, 1, 1), None);
    assert_eq!(dragged(&roots, &shown, 1, 2), None);
    assert_eq!(dragged(&roots, &shown, 4, 5), None);
    // Inside y's own rows (before y1) is still y's stretch for x: x goes before z, the next node beside it.
    assert_eq!(dragged(&roots, &shown, 1, 3).unwrap().ids.join(" "), "y x z");
    // Outside the stretch of its parent: nothing (moving to another node is "Move…").
    assert_eq!(dragged(&roots, &shown, 1, 0), None);
    assert_eq!(dragged(&roots, &shown, 1, 6), None);
    // The top level, and rows that do not exist.
    assert_eq!(dragged(&roots, &shown, 5, 0).unwrap().arguments(), ["node", "order", "/", "@q", "@p"]);
    assert_eq!(dragged(&roots, &shown, 9, 0), None);
    // A History header cannot be dragged.
    let old = vec![node("m", "", vec![]), node("n", "a", vec![])];
    assert_eq!(dragged(&old, &shown, 1, 0), None);
}
