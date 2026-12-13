//! Port of app/Sources/WorktreeKit/ViewMemory.swift
//!
//! The Swift keeps its values in `UserDefaults`; here they go through a [`Store`], which does not say where
//! they are kept: [`MemoryStore`] holds them in memory (for tests), [`FileStore`] in one JSON file whose path
//! the caller gives.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};

/// A value kept under a key: the kinds `UserDefaults` was given by the Swift app.
#[derive(Clone, Debug, PartialEq)]
pub enum StoredValue {
    /// A list of texts (`stringArray`).
    List(Vec<String>),
    /// A text (`string`).
    Text(String),
    /// A flag (`bool`).
    Flag(bool),
    /// A number (`double`), for the positions of dividers.
    Number(f64),
    /// Texts by name (`dictionary` of strings), for the hot keys' `shortcuts.custom`.
    Map(BTreeMap<String, String>),
}

/// Why a store could not be read or written.
#[derive(Debug)]
pub enum StoreError {
    /// The file could not be read or written.
    Io { path: PathBuf, source: std::io::Error },
    /// The file is not JSON, or not an object of the values a store keeps. It is never replaced.
    Invalid { path: PathBuf, reason: String },
    /// A value a store cannot keep (a number that is not finite: JSON has no NaN or infinity). Nothing is written.
    NotStorable { key: String, reason: String },
}

impl fmt::Display for StoreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            StoreError::Io { path, source } => write!(f, "{}: {source}", path.display()),
            StoreError::Invalid { path, reason } => {
                write!(f, "{} is not a store of the app's view settings: {reason}", path.display())
            }
            StoreError::NotStorable { key, reason } => write!(f, "\"{key}\" cannot be kept: {reason}"),
        }
    }
}

impl std::error::Error for StoreError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            StoreError::Io { source, .. } => Some(source),
            StoreError::Invalid { .. } | StoreError::NotStorable { .. } => None,
        }
    }
}

/// Where values are kept by key. Like `UserDefaults`, it is used through a shared reference: an implementation
/// guards its own state.
pub trait Store: Send + Sync {
    fn get(&self, key: &str) -> Option<StoredValue>;
    fn put(&self, key: &str, value: StoredValue) -> Result<(), StoreError>;
    fn remove(&self, key: &str) -> Result<(), StoreError>;

    /// Whether anything is kept under `key` (`object(forKey:) != nil`).
    fn contains(&self, key: &str) -> bool {
        self.get(key).is_some()
    }

    /// The list under `key`; `None` when there is none or the value is of another kind.
    fn list(&self, key: &str) -> Option<Vec<String>> {
        match self.get(key) {
            Some(StoredValue::List(list)) => Some(list),
            _ => None,
        }
    }

    /// The text under `key`; `None` when there is none or the value is of another kind.
    fn text(&self, key: &str) -> Option<String> {
        match self.get(key) {
            Some(StoredValue::Text(text)) => Some(text),
            _ => None,
        }
    }

    /// The flag under `key`; `None` when there is none or the value is of another kind.
    fn flag(&self, key: &str) -> Option<bool> {
        match self.get(key) {
            Some(StoredValue::Flag(flag)) => Some(flag),
            _ => None,
        }
    }

    /// The number under `key`; `None` when there is none or the value is of another kind.
    fn number(&self, key: &str) -> Option<f64> {
        match self.get(key) {
            Some(StoredValue::Number(number)) => Some(number),
            _ => None,
        }
    }

    /// The texts by name under `key`; `None` when there is none or the value is of another kind.
    fn map(&self, key: &str) -> Option<BTreeMap<String, String>> {
        match self.get(key) {
            Some(StoredValue::Map(map)) => Some(map),
            _ => None,
        }
    }
}

impl<S: Store + ?Sized> Store for Arc<S> {
    fn get(&self, key: &str) -> Option<StoredValue> {
        (**self).get(key)
    }
    fn put(&self, key: &str, value: StoredValue) -> Result<(), StoreError> {
        (**self).put(key, value)
    }
    fn remove(&self, key: &str) -> Result<(), StoreError> {
        (**self).remove(key)
    }
}

impl<S: Store + ?Sized> Store for &S {
    fn get(&self, key: &str) -> Option<StoredValue> {
        (**self).get(key)
    }
    fn put(&self, key: &str, value: StoredValue) -> Result<(), StoreError> {
        (**self).put(key, value)
    }
    fn remove(&self, key: &str) -> Result<(), StoreError> {
        (**self).remove(key)
    }
}

impl<S: Store + ?Sized> Store for Box<S> {
    fn get(&self, key: &str) -> Option<StoredValue> {
        (**self).get(key)
    }
    fn put(&self, key: &str, value: StoredValue) -> Result<(), StoreError> {
        (**self).put(key, value)
    }
    fn remove(&self, key: &str) -> Result<(), StoreError> {
        (**self).remove(key)
    }
}

/// Refuses a value no store keeps: a number that is not finite.
pub fn check_storable(key: &str, value: &StoredValue) -> Result<(), StoreError> {
    match value {
        StoredValue::Number(number) if !number.is_finite() => {
            Err(StoreError::NotStorable { key: key.to_string(), reason: format!("{number} is not a finite number") })
        }
        _ => Ok(()),
    }
}

fn locked<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    // A panic while the lock was held leaves whole values only (each change is one insert or remove).
    mutex.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Values in memory only: for tests.
#[derive(Debug, Default)]
pub struct MemoryStore {
    values: Mutex<BTreeMap<String, StoredValue>>,
}

impl MemoryStore {
    pub fn new() -> Self {
        Self::default()
    }
}

impl Store for MemoryStore {
    fn get(&self, key: &str) -> Option<StoredValue> {
        locked(&self.values).get(key).cloned()
    }
    fn put(&self, key: &str, value: StoredValue) -> Result<(), StoreError> {
        check_storable(key, &value)?;
        locked(&self.values).insert(key.to_string(), value);
        Ok(())
    }
    fn remove(&self, key: &str) -> Result<(), StoreError> {
        locked(&self.values).remove(key);
        Ok(())
    }
}

/// Every value in one JSON file at a path the caller gives: an object whose members are the keys, each a JSON
/// array of strings (list), a string (text), `true`/`false` (flag), a number, or an object of strings (map).
/// A missing file is an empty store; a file that is not such JSON is an error and is never replaced. Every
/// change writes the whole file again, through a temporary file in the same folder renamed over it.
#[derive(Debug)]
pub struct FileStore {
    path: PathBuf,
    values: Mutex<BTreeMap<String, StoredValue>>,
}

impl FileStore {
    /// Reads the file at `path`, or starts empty when there is none. Nothing is written until a change.
    pub fn open(path: impl Into<PathBuf>) -> Result<Self, StoreError> {
        let path = path.into();
        let values = match std::fs::read(&path) {
            Ok(bytes) => decode(&path, &bytes)?,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => BTreeMap::new(),
            Err(source) => return Err(StoreError::Io { path, source }),
        };
        Ok(FileStore { path, values: Mutex::new(values) })
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    fn write(&self, values: &BTreeMap<String, StoredValue>) -> Result<(), StoreError> {
        let io = |source| StoreError::Io { path: self.path.clone(), source };
        let mut object = serde_json::Map::new();
        for (key, value) in values {
            object.insert(key.clone(), encode(value));
        }
        let mut text = serde_json::to_string_pretty(&serde_json::Value::Object(object))
            .map_err(|e| StoreError::Invalid { path: self.path.clone(), reason: e.to_string() })?;
        text.push('\n');
        if let Some(parent) = self.path.parent().filter(|p| !p.as_os_str().is_empty()) {
            std::fs::create_dir_all(parent).map_err(io)?;
        }
        let mut temporary = self.path.clone().into_os_string();
        temporary.push(format!(".tmp-{}", std::process::id()));
        let temporary = PathBuf::from(temporary);
        std::fs::write(&temporary, text).map_err(io)?;
        if let Err(source) = std::fs::rename(&temporary, &self.path) {
            let _ = std::fs::remove_file(&temporary);
            return Err(io(source));
        }
        Ok(())
    }

    /// Applies `change` to a copy, writes it, and keeps it only when the file was written.
    fn change(&self, change: impl FnOnce(&mut BTreeMap<String, StoredValue>)) -> Result<(), StoreError> {
        let mut values = locked(&self.values);
        let mut next = values.clone();
        change(&mut next);
        self.write(&next)?;
        *values = next;
        Ok(())
    }
}

impl Store for FileStore {
    fn get(&self, key: &str) -> Option<StoredValue> {
        locked(&self.values).get(key).cloned()
    }
    fn put(&self, key: &str, value: StoredValue) -> Result<(), StoreError> {
        check_storable(key, &value)?;
        self.change(|values| {
            values.insert(key.to_string(), value);
        })
    }
    fn remove(&self, key: &str) -> Result<(), StoreError> {
        if !locked(&self.values).contains_key(key) {
            return Ok(());
        }
        self.change(|values| {
            values.remove(key);
        })
    }
}

fn encode(value: &StoredValue) -> serde_json::Value {
    use serde_json::Value;
    match value {
        StoredValue::List(list) => Value::Array(list.iter().cloned().map(Value::String).collect()),
        StoredValue::Text(text) => Value::String(text.clone()),
        StoredValue::Flag(flag) => Value::Bool(*flag),
        // `put` refuses a number that is not finite, so every number kept has a JSON form.
        StoredValue::Number(number) => serde_json::Number::from_f64(*number).map(Value::Number).unwrap_or(Value::Null),
        StoredValue::Map(map) => {
            Value::Object(map.iter().map(|(k, v)| (k.clone(), Value::String(v.clone()))).collect())
        }
    }
}

fn decode(path: &Path, bytes: &[u8]) -> Result<BTreeMap<String, StoredValue>, StoreError> {
    use serde_json::Value;
    let invalid = |reason: String| StoreError::Invalid { path: path.to_path_buf(), reason };
    let parsed: Value = serde_json::from_slice(bytes).map_err(|e| invalid(format!("not JSON ({e})")))?;
    let Value::Object(object) = parsed else { return Err(invalid("not a JSON object".to_string())) };
    let mut values = BTreeMap::new();
    for (key, value) in object {
        let stored = match value {
            Value::String(text) => StoredValue::Text(text),
            Value::Bool(flag) => StoredValue::Flag(flag),
            Value::Number(number) => match number.as_f64() {
                Some(number) => StoredValue::Number(number),
                None => return Err(invalid(format!("the number of \"{key}\" cannot be read"))),
            },
            Value::Array(items) => {
                let mut list = Vec::with_capacity(items.len());
                for item in items {
                    let Value::String(text) = item else {
                        return Err(invalid(format!("the list of \"{key}\" holds something other than text")));
                    };
                    list.push(text);
                }
                StoredValue::List(list)
            }
            Value::Object(members) => {
                let mut map = BTreeMap::new();
                for (name, item) in members {
                    let Value::String(text) = item else {
                        return Err(invalid(format!("\"{key}\" holds something other than text")));
                    };
                    map.insert(name, text);
                }
                StoredValue::Map(map)
            }
            Value::Null => return Err(invalid(format!("\"{key}\" is null"))),
        };
        values.insert(key, stored);
    }
    Ok(values)
}

/// What the app remembers about how things were left on screen: which nodes of the tree are closed,
/// which folders of a node's files are closed, which email conversations are open, whether hidden
/// ones are shown. Kept in the app's preferences on this Mac, never in the tree's folders.
#[derive(Debug, Clone)]
pub struct ViewMemory<S: Store> {
    store: S,
}

impl<S: Store> ViewMemory<S> {
    pub fn new(store: S) -> Self {
        ViewMemory { store }
    }

    pub fn store(&self) -> &S {
        &self.store
    }

    /// `what` is the kind of thing remembered; `scope` is the tree's folder or a node's id.
    pub fn key(what: &str, scope: &str) -> String {
        format!("view.{what}.{scope}")
    }

    pub fn set(&self, key: &str) -> BTreeSet<String> {
        self.store.list(key).unwrap_or_default().into_iter().collect()
    }

    /// An empty set takes the entry away, so nodes that were never touched leave nothing behind.
    pub fn save_set(&self, value: &BTreeSet<String>, key: &str) -> Result<(), StoreError> {
        if value.is_empty() {
            self.store.remove(key)
        } else {
            // A `BTreeSet` iterates in sorted order: the Swift's `value.sorted()`.
            self.store.put(key, StoredValue::List(value.iter().cloned().collect()))
        }
    }

    pub fn text(&self, key: &str) -> Option<String> {
        self.store.text(key)
    }

    pub fn save_text(&self, value: Option<&str>, key: &str) -> Result<(), StoreError> {
        match value {
            Some(value) => self.store.put(key, StoredValue::Text(value.to_string())),
            None => self.store.remove(key),
        }
    }

    pub fn flag(&self, key: &str) -> bool {
        self.store.flag(key).unwrap_or(false)
    }

    pub fn save_flag(&self, value: bool, key: &str) -> Result<(), StoreError> {
        if value { self.store.put(key, StoredValue::Flag(true)) } else { self.store.remove(key) }
    }
}
