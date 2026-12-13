//! The commands of the trash: `trash list / restore / delete / empty`. Ports of their handlers in src/main.ts.

use super::Context;
use crate::brand;
use crate::errors::{Error, Result};
use crate::ports::iso;
use crate::store::load_tree;
use crate::trash;
use worktrail_contract::{TrashErased, TrashRestored, Trashed};

fn homes(cx: &Context) -> Result<Vec<String>> {
    let tree = load_tree(&cx.config.root()?)?;
    Ok(trash::trash_homes(&tree, cx.config.value(&brand::env("MEETINGS_DIR"))))
}

pub fn list(cx: &Context) -> Result<Vec<Trashed>> {
    trash::list_trash(&homes(cx)?)
}

pub fn restore(cx: &Context, item: &str, to: Option<&str>) -> Result<TrashRestored> {
    trash::restore_trash(&homes(cx)?, item, to)
}

/// Erases the named items for good; without `confirmed` it says what would go and erases nothing.
pub fn delete(cx: &Context, items: &[String], confirmed: bool) -> Result<TrashErased> {
    trash::delete_trash(&homes(cx)?, items, confirmed)
}

/// Erases everything, or what was removed more than `older_than_days` days ago; only when `confirmed`.
pub fn empty(cx: &Context, older_than_days: Option<u64>, confirmed: bool) -> Result<TrashErased> {
    let homes = homes(cx)?;
    let limit = match older_than_days {
        None => None,
        Some(days) => {
            let span = i64::try_from(days).ok().and_then(|d| d.checked_mul(86_400_000)).map(jiff::SignedDuration::from_millis);
            let at = span.and_then(|span| cx.clock.now().checked_sub(span).ok());
            Some(iso(at.ok_or_else(|| Error::internal("Invalid time value"))?))
        }
    };
    trash::empty_trash(&homes, limit, confirmed)
}
