//! Port of `readJson` and `writeJson` (src/store.ts).
//!
//! A file is read into an object that keeps the order of its keys and every key this program does not know, and
//! is written back the same way, in upstream's layout (two spaces, a final newline), through a temporary file.

use crate::errors::{Error, Result};
use serde::Serialize;
use serde_json::Value;
use worktrail_contract::Object;

pub fn read_json(path: &str) -> Result<Value> {
    let cannot = |why: String| Error::new("data", format!("Cannot read {path}: {why}"));
    let text = std::fs::read_to_string(path).map_err(|e| cannot(e.to_string()))?;
    serde_json::from_str(&text).map(js_ordered).map_err(|e| cannot(e.to_string()))
}

/// A key that JavaScript treats as an index of an array: "0", "17", up to 4294967294, written without zeros in front.
fn index_key(key: &str) -> Option<u32> {
    if key.is_empty() || (key.len() > 1 && key.starts_with('0')) || !key.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    key.parse::<u32>().ok().filter(|n| *n < u32::MAX)
}

/// The keys of an object in the order JavaScript keeps them: the index keys first, by number, then the others
/// as they were written. Upstream reads every file with `JSON.parse`, which puts them so.
pub fn js_order(object: Object) -> Object {
    if !object.keys().any(|k| index_key(k).is_some()) {
        return object;
    }
    let (mut numbered, named): (Vec<_>, Vec<_>) = object.into_iter().partition(|(k, _)| index_key(k).is_some());
    numbered.sort_by_key(|(k, _)| index_key(k));
    numbered.into_iter().chain(named).collect()
}

pub fn js_ordered(value: Value) -> Value {
    match value {
        Value::Object(object) => Value::Object(js_order(object.into_iter().map(|(k, v)| (k, js_ordered(v))).collect())),
        Value::Array(items) => Value::Array(items.into_iter().map(js_ordered).collect()),
        other => other,
    }
}

pub fn read_object(path: &str) -> Result<Object> {
    match read_json(path)? {
        Value::Object(object) => Ok(object),
        _ => Err(Error::new("data", format!("Cannot read {path}: it is not a JSON object"))),
    }
}

/// The text upstream's `JSON.stringify(value, null, 2)` gives, with the final newline.
pub fn pretty(value: &impl Serialize) -> String {
    let mut text = serde_json::to_string_pretty(value).expect("the value is JSON");
    text.push('\n');
    text
}

pub fn write_json(path: &str, value: &impl Serialize) -> Result<()> {
    let tmp = format!("{path}.tmp-{}", std::process::id());
    std::fs::write(&tmp, pretty(value))?;
    std::fs::rename(&tmp, path)?;
    Ok(())
}
