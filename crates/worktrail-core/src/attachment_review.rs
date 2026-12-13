//! Port of src/attachmentReview.ts — which saved attachments of a node are still current, and which were
//! replaced by a later one (`attachment review`); and the attachments' History (`attachment archive / unarchive
//! / keep`). History is a flag on the attachment in its email.json (`archived`): it only says where lists show
//! the file. Nothing moves on disk.
//!
//! The review does not read what the files say. It compares, inside one node:
//!   - "copy":    the same content (size, then a hash) saved with more than one email;
//!   - "older":   the same name with other content, sent earlier than the latest one;
//!   - "similar": the same name but for a version ending (_v2, _vFinal, (1), draft…), sent earlier.
//!
//! A proposal is `strong` when the tool can stand behind it: a copy, or an older file of the same conversation.
//! An attachment the user said is current (`current`: when) is not proposed again, until an attachment saved in
//! the node after that takes its place.

use crate::emails::{EmailEntry, attachments_mut, attachments_of, read_emails, saved_file, text_of};
use crate::errors::Result;
use crate::hash::sha256_hex;
use crate::mail_folders::{find_attachments, save_touched};
use crate::paths::{exists, is_absolute, join_tidy};
use crate::store::{Cx, TreeNode};
use crate::text::{compare, js_re, js_trim, utf16_len};
use serde_json::{Value, json};
use std::cmp::Ordering;

struct Held {
    /// The email's place among the node's emails, and the attachment's among its email's.
    e: usize,
    a: usize,
    path: String,
    /// For the order in time: when its email was sent (else received, else saved); for a kept copy, its latest
    /// copy's.
    at: String,
    /// When the node got it (its email was saved); for a kept copy, its latest copy's.
    known: String,
}

fn held(emails: &[EmailEntry]) -> Vec<Held> {
    let mut out = Vec::new();
    for (e, entry) in emails.iter().enumerate() {
        let time = |key: &str| entry.email.get(key).and_then(Value::as_str);
        for (a, attachment) in attachments_of(&entry.email).iter().enumerate() {
            let Some(file) = saved_file(attachment) else { continue };
            out.push(Held {
                e,
                a,
                path: join_tidy(&entry.dir, file),
                at: time("sent").or(time("received")).or(time("added")).unwrap_or("").to_string(),
                known: time("added").unwrap_or("").to_string(),
            });
        }
    }
    out
}

/// The paths given, each once (as upstream's set of the paths, before they are looked for).
fn once(node: &TreeNode, files: &[String]) -> Vec<String> {
    let mut paths: Vec<String> = Vec::new();
    for file in files {
        let path = if is_absolute(file) { file.clone() } else { join_tidy(&node.dir, file) };
        if !paths.contains(&path) {
            paths.push(path);
        }
    }
    paths
}

fn names(emails: &[EmailEntry], found: &[(usize, usize)]) -> Vec<Value> {
    found.iter().map(|(e, a)| attachments_of(&emails[*e].email)[*a].get("name").cloned().unwrap_or(Value::Null)).collect()
}

/// Puts saved attachments in the node's History, or takes them out. One taken out is the user's word that it
/// is current, so the review does not propose it again.
pub fn archive_attachments(cx: &Cx, node: &TreeNode, files: &[String], archived: bool) -> Result<Value> {
    let mut emails = read_emails(node)?;
    let found = find_attachments(node, &emails, &once(node, files))?;
    for (e, a) in &found {
        if let Some(attachment) = attachments_mut(&mut emails[*e].email)[*a].as_object_mut() {
            if archived {
                attachment.insert("archived".into(), json!(true));
                attachment.shift_remove("current");
            } else {
                attachment.shift_remove("archived");
                attachment.insert("current".into(), json!(cx.now()));
            }
        }
    }
    save_touched(&emails, &found)?;
    Ok(json!({ "node": node.path, "archived": archived, "attachments": names(&emails, &found) }))
}

/// The user's word that these attachments are current: the review does not propose them again.
pub fn keep_attachments(cx: &Cx, node: &TreeNode, files: &[String]) -> Result<Value> {
    let mut emails = read_emails(node)?;
    let found = find_attachments(node, &emails, &once(node, files))?;
    let when = cx.now();
    for (e, a) in &found {
        if let Some(attachment) = attachments_mut(&mut emails[*e].email)[*a].as_object_mut() {
            attachment.insert("current".into(), json!(when));
        }
    }
    save_touched(&emails, &found)?;
    Ok(json!({ "node": node.path, "current": names(&emails, &found) }))
}

/// The items that share a key, in groups of more than one, in the order their keys first came.
fn groups(items: &[usize], key: impl Fn(usize) -> Option<String>) -> Vec<Vec<usize>> {
    let mut map: Vec<(String, Vec<usize>)> = Vec::new();
    for item in items {
        let Some(k) = key(*item) else { continue };
        match map.iter_mut().find(|(known, _)| *known == k) {
            Some((_, group)) => group.push(*item),
            None => map.push((k, vec![*item])),
        }
    }
    map.into_iter().map(|(_, group)| group).filter(|group| group.len() > 1).collect()
}

/// A name without its extension and version endings; none when too little is left to compare.
fn stem(name: &str) -> Option<String> {
    let ending = js_re!(r"(?i)(?:{S}*\((?:version{S}*)?[0-9]+\)|[\s_-]+(?:v[\p{L}\p{N}.]{0,14}|draft|final|clean|updated|revised|copy))$".replace(r"[\s_-]", "(?:{S}|[_-])"));
    let dot = name.rfind('.').filter(|dot| *dot > 0);
    let extension = dot.map(|dot| name[dot..].to_lowercase()).unwrap_or_default();
    let lower = dot.map(|dot| &name[..dot]).unwrap_or(name).to_lowercase();
    let mut base = js_trim(&lower).to_string();
    while ending.is_match(&base) {
        base = js_trim(&ending.replace(&base, "")).to_string();
    }
    let base = js_re!(r"(?:{S}|[_-])+").replace_all(&base, " ").into_owned();
    if utf16_len(&base) >= 3 { Some(format!("{base}{extension}")) } else { None }
}

fn units(a: &str, b: &str) -> Ordering {
    a.encode_utf16().cmp(b.encode_utf16())
}

pub fn review_attachments(node: &TreeNode) -> Result<Vec<Value>> {
    let emails = read_emails(node)?;
    let mut all = held(&emails);
    let attachment = |h: &Held| &attachments_of(&emails[h.e].email)[h.a];
    let weight = |h: &Held| -> i64 { i64::from(attachment(h).get("document").is_some_and(|d| crate::emails::truthy(Some(d)))) * 4 + i64::from(attachment(h).get("mailFolder").is_some()) };
    let open: Vec<usize> = (0..all.len()).filter(|i| !crate::emails::truthy(attachment(&all[*i]).get("archived")) && exists(&all[*i].path)).collect();
    let mut proposals: Vec<Value> = Vec::new();
    let mut gone: Vec<usize> = Vec::new();
    let email_of = |h: &Held, key: &str| emails[h.e].email.get(key).cloned();
    let conversation = |h: &Held| emails[h.e].email.get("conversationId").cloned().unwrap_or(Value::Null);

    // Later first; among files of one moment, the one the user did something with.
    let newest_first = |all: &[Held], a: usize, b: usize| compare(&all[b].at, &all[a].at).then((weight(&all[b]) - weight(&all[a])).cmp(&0)).then_with(|| compare(&all[a].path, &all[b].path));

    let mut propose = |all: &[Held], gone: &mut Vec<usize>, old: usize, keeper: usize, reason: &str, strong: bool| {
        gone.push(old);
        let (o, k) = (&all[old], &all[keeper]);
        let is_document = attachment(o).get("document") == Some(&Value::Bool(true));
        // The user's word stands against what the node held when it was given.
        if let Some(current) = attachment(o).get("current").and_then(Value::as_str)
            && units(&k.known, current) != Ordering::Greater {
                return;
            }
        let mut proposal = serde_json::Map::new();
        proposal.insert("node".into(), json!(node.path));
        proposal.insert("file".into(), json!(o.path));
        for key in ["name", "size"] {
            if let Some(value) = attachment(o).get(key) {
                proposal.insert(key.into(), value.clone());
            }
        }
        if let Some(sent) = email_of(o, "sent") {
            proposal.insert("sent".into(), sent);
        }
        let mut of = serde_json::Map::new();
        for key in ["key", "subject"] {
            if let Some(value) = email_of(o, key) {
                of.insert(key.into(), value);
            }
        }
        proposal.insert("email".into(), Value::Object(of));
        proposal.insert("reason".into(), json!(reason));
        proposal.insert("strong".into(), json!(strong && !crate::emails::truthy(attachment(o).get("document"))));
        proposal.insert("document".into(), json!(is_document));
        let mut by = serde_json::Map::new();
        by.insert("file".into(), json!(k.path));
        if let Some(name) = attachment(k).get("name") {
            by.insert("name".into(), name.clone());
        }
        for key in ["sent", "subject"] {
            if let Some(value) = email_of(k, key) {
                by.insert(key.into(), value);
            }
        }
        proposal.insert("replacedBy".into(), Value::Object(by));
        proposals.push(Value::Object(proposal));
    };

    // Copies: the same bytes. Only files of the same size are read.
    let mut digest: Vec<(usize, String)> = Vec::new();
    for group in groups(&open, |i| Some(attachment(&all[i]).get("size").map(|s| s.to_string()).unwrap_or_else(|| "undefined".to_string()))) {
        for i in group {
            digest.push((i, sha256_hex(&std::fs::read(&all[i].path)?)));
        }
    }
    // The conversations a kept file came with, its copies' ones included.
    let mut threads: Vec<(usize, Vec<Value>)> = Vec::new();
    let digested: Vec<usize> = digest.iter().map(|(i, _)| *i).collect();
    for mut group in groups(&digested, |i| digest.iter().find(|(d, _)| *d == i).map(|(_, hash)| hash.clone())) {
        // The copy to keep: the one the user marked, else the latest.
        group.sort_by(|a, b| (weight(&all[*b]) - weight(&all[*a])).cmp(&0).then_with(|| newest_first(&all, *a, *b)));
        let keeper = group[0];
        threads.push((keeper, group.iter().map(|i| conversation(&all[*i])).collect()));
        // The content is as recent as its latest copy, whichever copy is kept.
        let latest = |pick: fn(&Held) -> &String| group.iter().map(|i| pick(&all[*i]).clone()).max_by(|a, b| units(a, b)).unwrap_or_default();
        let (at, known) = (latest(|h| &h.at), latest(|h| &h.known));
        all[keeper].at = at;
        all[keeper].known = known;
        for old in &group[1..] {
            propose(&all, &mut gone, *old, keeper, "copy", true);
        }
    }

    // The same name with other content: the latest is the current one.
    let left: Vec<usize> = open.iter().copied().filter(|i| !gone.contains(i)).collect();
    for mut group in groups(&left, |i| Some(text_of(attachment(&all[i]), "name").unwrap_or("").to_lowercase())) {
        group.sort_by(|a, b| newest_first(&all, *a, *b));
        let keeper = group[0];
        let same = threads.iter().find(|(k, _)| *k == keeper).map(|(_, set)| set.clone()).unwrap_or_else(|| vec![conversation(&all[keeper])]);
        for old in &group[1..] {
            let theirs = conversation(&all[*old]);
            propose(&all, &mut gone, *old, keeper, "older", !theirs.is_null() && same.contains(&theirs));
        }
    }

    // The same name but for a version ending.
    let left: Vec<usize> = open.iter().copied().filter(|i| !gone.contains(i)).collect();
    for mut group in groups(&left, |i| stem(text_of(attachment(&all[i]), "name").unwrap_or(""))) {
        group.sort_by(|a, b| newest_first(&all, *a, *b));
        for old in &group[1..] {
            propose(&all, &mut gone, *old, group[0], "similar", false);
        }
    }

    let by_name = |p: &Value| p.get("replacedBy").and_then(|r| text_of(r, "name")).unwrap_or("").to_string();
    let sent = |p: &Value| text_of(p, "sent").unwrap_or("").to_string();
    proposals.sort_by(|a, b| compare(&by_name(a), &by_name(b)).then_with(|| compare(&sent(a), &sent(b))));
    Ok(proposals)
}
