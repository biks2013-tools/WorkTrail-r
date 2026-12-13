//! Carried from app/Tests/WorktreeKitTests/ViewMemoryTests.swift, with tests of our own for the stores.

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;
use std::sync::Arc;

use worktrail_view::memory::{FileStore, MemoryStore, Store, StoreError, StoredValue, ViewMemory};

/// A fresh folder under the system's temporary folder, removed when dropped.
struct Scratch(PathBuf);

impl Scratch {
    fn new(label: &str) -> Self {
        let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
        let path = std::env::temp_dir().join(format!("vb-{label}-{}-{nanos}", std::process::id()));
        std::fs::create_dir_all(&path).unwrap();
        Scratch(path)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn set(items: &[&str]) -> BTreeSet<String> {
    items.iter().map(|s| s.to_string()).collect()
}

#[test]
fn remembers_sets_and_flags_per_key_and_leaves_nothing_for_empty_ones() {
    let defaults = Arc::new(MemoryStore::new());
    let memory = ViewMemory::new(defaults.clone());
    let first = ViewMemory::<MemoryStore>::key("files.closed", "node-1");
    let second = ViewMemory::<MemoryStore>::key("files.closed", "node-2");

    assert!(memory.set(&first).is_empty());
    memory.save_set(&set(&["build", "docs/old"]), &first).unwrap();
    assert_eq!(ViewMemory::new(defaults.clone()).set(&first), set(&["build", "docs/old"]));
    assert!(memory.set(&second).is_empty());

    memory.save_set(&set(&[]), &first).unwrap();
    assert!(!defaults.contains(&first));

    assert!(!memory.flag("view.showHidden"));
    memory.save_flag(true, "view.showHidden").unwrap();
    assert!(memory.flag("view.showHidden"));
    memory.save_flag(false, "view.showHidden").unwrap();
    assert!(!defaults.contains("view.showHidden"));
}

// Tests of our own.

#[test]
fn the_same_holds_for_a_file_store_read_again() {
    let scratch = Scratch::new("memory");
    let path = scratch.0.join("nested").join("view.json");
    let memory = ViewMemory::new(FileStore::open(&path).unwrap());
    assert!(!path.exists(), "nothing is written before a change");
    let first = ViewMemory::<FileStore>::key("files.closed", "node-1");
    memory.save_set(&set(&["docs/old", "build"]), &first).unwrap();
    memory.save_flag(true, "view.showHidden").unwrap();
    memory.save_text(Some("Κείμενο"), "view.text").unwrap();

    let again = ViewMemory::new(FileStore::open(&path).unwrap());
    assert_eq!(again.set(&first), set(&["build", "docs/old"]));
    assert!(again.flag("view.showHidden"));
    assert_eq!(again.text("view.text").as_deref(), Some("Κείμενο"));
    // The list is kept sorted, as the Swift's `value.sorted()`.
    assert_eq!(again.store().list(&first), Some(vec!["build".to_string(), "docs/old".to_string()]));

    again.save_set(&BTreeSet::new(), &first).unwrap();
    again.save_flag(false, "view.showHidden").unwrap();
    again.save_text(None, "view.text").unwrap();
    let text = std::fs::read_to_string(&path).unwrap();
    assert_eq!(text.trim(), "{}");
    // No temporary file is left beside it.
    let names: Vec<_> = std::fs::read_dir(path.parent().unwrap()).unwrap().map(|e| e.unwrap().file_name()).collect();
    assert_eq!(names, vec![std::ffi::OsString::from("view.json")]);
}

#[test]
fn a_store_file_that_is_not_json_is_an_error_and_stays_as_it_was() {
    let scratch = Scratch::new("notjson");
    let path = scratch.0.join("view.json");
    std::fs::write(&path, "not json {").unwrap();
    assert!(matches!(FileStore::open(&path), Err(StoreError::Invalid { .. })));
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "not json {");

    for wrong in ["[1, 2]", "{\"a\": [1]}", "{\"a\": null}", "{\"a\": {\"b\": 1}}"] {
        std::fs::write(&path, wrong).unwrap();
        let error = FileStore::open(&path).unwrap_err();
        assert!(matches!(error, StoreError::Invalid { .. }), "{wrong}");
        assert!(error.to_string().contains("view.json"));
    }
}

#[test]
fn a_missing_file_is_an_empty_store_and_values_of_every_kind_come_back() {
    let scratch = Scratch::new("kinds");
    let path = scratch.0.join("view.json");
    let store = FileStore::open(&path).unwrap();
    assert_eq!(store.get("anything"), None);
    store.put("list", StoredValue::List(vec!["b".into(), "a".into()])).unwrap();
    store.put("text", StoredValue::Text("x".into())).unwrap();
    store.put("flag", StoredValue::Flag(false)).unwrap();
    store.put("number", StoredValue::Number(312.5)).unwrap();
    store.put("whole", StoredValue::Number(300.0)).unwrap();
    store.put("map", StoredValue::Map(BTreeMap::from([("refresh".into(), "cmd+u".into())]))).unwrap();
    store.remove("never-there").unwrap();

    let again = FileStore::open(&path).unwrap();
    assert_eq!(again.list("list"), Some(vec!["b".to_string(), "a".to_string()]));
    assert_eq!(again.text("text").as_deref(), Some("x"));
    assert_eq!(again.flag("flag"), Some(false));
    assert_eq!(again.number("number"), Some(312.5));
    assert_eq!(again.number("whole"), Some(300.0));
    assert_eq!(again.map("map").unwrap().get("refresh").map(String::as_str), Some("cmd+u"));
    // A value of another kind reads as nothing of the kind asked for.
    assert_eq!(again.list("text"), None);
    assert_eq!(again.flag("text"), None);
    assert!(!ViewMemory::new(&again).flag("text"));
    assert!(ViewMemory::new(&again).set("text").is_empty());
}

#[test]
fn a_number_that_is_not_finite_is_refused_and_nothing_is_written() {
    let scratch = Scratch::new("nan");
    let path = scratch.0.join("view.json");
    let store = FileStore::open(&path).unwrap();
    store.put("view.split.files", StoredValue::Number(410.0)).unwrap();
    for bad in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        assert!(matches!(store.put("view.split.files", StoredValue::Number(bad)), Err(StoreError::NotStorable { .. })));
        assert!(matches!(MemoryStore::new().put("k", StoredValue::Number(bad)), Err(StoreError::NotStorable { .. })));
    }
    assert_eq!(FileStore::open(&path).unwrap().number("view.split.files"), Some(410.0));
}

#[test]
fn a_store_works_behind_a_box_and_everything_is_send_and_sync() {
    fn send_sync<T: Send + Sync>() {}
    send_sync::<ViewMemory<Box<dyn Store + Send + Sync>>>();
    send_sync::<FileStore>();
    send_sync::<MemoryStore>();
    send_sync::<StoreError>();
    send_sync::<worktrail_view::shortcuts::ShortcutMap>();
    send_sync::<worktrail_view::paste::ClipboardContent>();
    send_sync::<worktrail_view::prompt_history::PromptHistory>();
    send_sync::<worktrail_view::split_memory::SplitPanes>();
    let store: Box<dyn Store + Send + Sync> = Box::new(MemoryStore::new());
    let memory = ViewMemory::new(store);
    memory.save_flag(true, "view.showHidden").unwrap();
    assert!(memory.flag("view.showHidden"));
}
