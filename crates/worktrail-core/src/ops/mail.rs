//! The mail commands: `email …`, `attachment …` (but `copy`, which is with the files), `mailbox …`, `mail …`
//! and `doc mail`. What reaches the mailbox goes through the `Mail` port; what each command may ask of it is
//! decided in `emails`, `mailbox_folder` and `outgoing`, and held by tests (`tests/mail_rules.rs`).
//!
//! The answers are JSON objects, not types of the contract: an email is kept as the object its file holds, and
//! its views carry what that object has, keys this program does not know included.
//!
//! Each function reads its settings in the order upstream's handler does (the mail command before or after the
//! tree), so that a missing setting is reported the same.

use super::Context;
use crate::documents::{find_document, read_documents};
use crate::emails::{self, AddOptions, CleanWork, EmailEntry, Mailer};
use crate::errors::{Error, Result};
use crate::ports::iso;
use crate::store::{NodeIx, Tree, load_tree, resolve_node, resolve_parent, save_node, subtree, to_trash, trash_home};
use crate::text::js_re;
use crate::{attachment_review, brand, mail_folders, mailbox_folder, outgoing};
use serde_json::{Value, json};

pub use crate::outgoing::DraftOptions;

fn mailer<'a>(cx: &'a Context) -> Result<Mailer<'a>> {
    Ok(Mailer { port: cx.mail, command: cx.config.mail_command()? })
}

fn open(cx: &Context, node: &str) -> Result<(Tree, NodeIx)> {
    let tree = load_tree(&cx.config.root()?)?;
    let ix = resolve_node(&tree, node)?;
    Ok((tree, ix))
}

/// The node, or with `recursive` it and every node under it; "/" is the whole tree (nothing without
/// `recursive`).
fn scope(tree: &Tree, node: &str, recursive: bool) -> Result<Vec<NodeIx>> {
    Ok(match resolve_parent(tree, node)? {
        Some(start) if recursive => subtree(tree, start),
        Some(start) => vec![start],
        None if recursive => (0..tree.all.len()).collect(),
        None => Vec::new(),
    })
}

fn with_node(node: &str, view: serde_json::Map<String, Value>) -> Value {
    let mut out = serde_json::Map::new();
    out.insert("node".into(), json!(node));
    out.extend(view);
    Value::Object(out)
}

/// A day, yyyy-MM-dd, that is one of the calendar.
pub fn is_day(value: &str) -> bool {
    js_re!(r"^[0-9]{4}-[0-9][0-9]-[0-9][0-9]$").is_match(value) && value.parse::<jiff::civil::Date>().is_ok()
}

/* ---------- the mailbox, read ---------- */

/// `top`: 1 to 5000 (25 when not given). `not_in`: a node whose saved emails, and those of the nodes under it,
/// are left out. `after`: a day.
pub fn email_search(cx: &Context, text: &str, top: Option<u64>, not_in: Option<&str>, after: Option<&str>) -> Result<Vec<Value>> {
    if after.is_some_and(|after| !is_day(after)) {
        return Err(Error::usage("--after must be a day, yyyy-MM-dd."));
    }
    let tree;
    let mut skip = Vec::new();
    if let Some(not_in) = not_in {
        tree = load_tree(&cx.config.root()?)?;
        skip = subtree(&tree, resolve_node(&tree, not_in)?).into_iter().map(|ix| tree.node(ix)).collect();
    }
    emails::search_mailbox(&mailer(cx)?, text, top, &skip, after)
}

pub fn email_peek(cx: &Context, message: &str) -> Result<Value> {
    let mail = mailer(cx)?;
    emails::peek_mailbox(&mail, message, &load_tree(&cx.config.root()?)?.all)
}

/// The mailbox's folders, for choosing one.
pub fn email_folders(cx: &Context, matching: Option<&str>) -> Result<Vec<Value>> {
    mailbox_folder::list_mailbox_folders(&mailer(cx)?, matching)
}

/* ---------- a node's emails ---------- */

pub fn email_add(cx: &Context, node: &str, message: &str, thread: bool, attachments: bool, only: &[String], note: Option<&str>) -> Result<Value> {
    let (tree, ix) = open(cx, node)?;
    if !attachments && !only.is_empty() {
        return Err(Error::usage("--no-attachments and --attachment cannot be used together."));
    }
    let node = tree.node(ix);
    let saved = emails::add_email(&cx.cx(), &mailer(cx)?, node, message, &AddOptions { thread, attachments, only, note })?;
    Ok(json!({ "node": node.path, "emails": saved }))
}

pub fn email_list(cx: &Context, node: &str, recursive: bool, preview: bool) -> Result<Vec<Value>> {
    let tree = load_tree(&cx.config.root()?)?;
    let mut rows = Vec::new();
    for ix in scope(&tree, node, recursive)? {
        let node = tree.node(ix);
        for entry in emails::read_emails(node)? {
            let mut view = emails::email_view(&entry, Some(node));
            if preview {
                let (text, chars) = emails::email_preview(&entry)?;
                view.insert("preview".into(), json!(text));
                view.insert("chars".into(), json!(chars));
            }
            rows.push(with_node(&node.path, view));
        }
    }
    Ok(rows)
}

pub fn email_show(cx: &Context, node: &str, email: &str) -> Result<Value> {
    let (tree, ix) = open(cx, node)?;
    let node = tree.node(ix);
    let entry = emails::find_email(node, email)?;
    let mut view = emails::email_view(&entry, Some(node));
    let body = view["body"].as_str().unwrap_or("").to_string();
    let text = if crate::paths::exists(&body) { String::from_utf8_lossy(&std::fs::read(&body)?).into_owned() } else { String::new() };
    view.insert("text".into(), json!(text));
    Ok(with_node(&node.path, view))
}

/// Records when the node's mail was last brought up to date: now, or `at` (a day, or a time with or without a
/// zone; without one it is on the user's clock). Never in the future.
pub fn email_checked(cx: &Context, node: &str, at: Option<&str>) -> Result<Value> {
    let (mut tree, ix) = open(cx, node)?;
    let now = cx.clock.now();
    let stamp = match at {
        None => iso(now),
        Some(at) => {
            let refused = || Error::usage("--at must be a day (yyyy-MM-dd) or a time (yyyy-MM-ddTHH:mm[:ss][Z|±hh:mm]).");
            let time = moment(cx, at).ok_or_else(refused)?;
            if time.as_millisecond() > now.as_millisecond() + 60_000 {
                return Err(Error::usage("--at cannot be in the future."));
            }
            iso(time)
        }
    };
    let node = &mut tree.all[ix];
    let previous = node.data.or_null("mailChecked");
    node.data.set("mailChecked", json!(stamp));
    save_node(&cx.cx(), node)?;
    Ok(json!({ "id": node.data.id(), "path": node.path, "mailChecked": stamp, "previous": previous }))
}

/// The moment a day or a time names, as upstream reads the forms it documents: a day is its start on the
/// user's clock; a time without a zone is on the user's clock.
fn moment(cx: &Context, at: &str) -> Option<jiff::Timestamp> {
    let shape = js_re!(r"^([0-9]{4}-[0-9][0-9]-[0-9][0-9])(?:[T ]([0-9][0-9]):([0-9][0-9])(?::([0-9][0-9])(?:\.([0-9]{1,9}))?)?)?(?: ?(Z|[+-][0-9][0-9]:?[0-9][0-9]))?$").captures(at)?;
    let day: jiff::civil::Date = shape[1].parse().ok()?;
    let part = |i: usize| shape.get(i).map(|m| m.as_str());
    if part(2).is_none() && part(6).is_some() {
        return None;
    }
    let number = |i: usize| part(i).map(|t| t.parse::<i8>().unwrap_or(99)).unwrap_or(0);
    let nanos = part(5).map(|digits| format!("{digits:0<9}").parse::<i32>().unwrap_or(0)).unwrap_or(0);
    let civil = jiff::civil::Time::new(number(2), number(3), number(4), nanos).ok().map(|time| day.to_datetime(time))?;
    match part(6) {
        None => cx.clock.local(cx.clock.now()).time_zone().to_zoned_datetime(civil).ok().map(|z| z.timestamp()),
        Some("Z") => jiff::tz::TimeZone::UTC.to_zoned_datetime(civil).ok().map(|z| z.timestamp()),
        Some(offset) => {
            let digits: String = offset.chars().filter(char::is_ascii_digit).collect();
            let seconds = digits[..2].parse::<i32>().ok()? * 3600 + digits[2..].parse::<i32>().ok()? * 60;
            let offset = jiff::tz::Offset::from_seconds(if offset.starts_with('-') { -seconds } else { seconds }).ok()?;
            offset.to_timestamp(civil).ok()
        }
    }
}

pub fn email_hide(cx: &Context, node: &str, emails: &[String], hidden: bool) -> Result<Value> {
    let (tree, ix) = open(cx, node)?;
    let node = tree.node(ix);
    let mut entries = emails.iter().map(|e| emails::find_email(node, e)).collect::<Result<Vec<_>>>()?;
    emails::hide_emails(node, &mut entries, hidden)
}

/// Moves the saved copy of an email to the trash. The mailbox is not touched.
pub fn email_remove(cx: &Context, node: &str, email: &str, confirmed: bool) -> Result<Value> {
    let (tree, ix) = open(cx, node)?;
    let entry = emails::find_email(tree.node(ix), email)?;
    let subject = entry.email.get("subject").cloned().unwrap_or(Value::Null);
    if !confirmed {
        return Err(Error::usage(format!("This moves the saved copy of \"{}\" to the trash. Repeat with --confirm.", subject.as_str().unwrap_or("undefined"))));
    }
    let moved = to_trash(&cx.cx(), &trash_home(&tree, ix), &entry.dir)?;
    Ok(json!({ "node": tree.node(ix).path, "removed": subject, "movedTo": moved }))
}

/* ---------- disclaimers ---------- */

pub fn email_disclaimers(cx: &Context, node: &str, emails: &[String]) -> Result<Vec<Value>> {
    let (tree, ix) = open(cx, node)?;
    emails.iter().map(|email| emails::email_disclaimers(&emails::find_email(tree.node(ix), email)?)).collect()
}

/// "<from>-<to>", line numbers of body.md counted from 0.
fn ranges(values: &[String]) -> Result<Vec<(u64, u64)>> {
    values
        .iter()
        .map(|value| match js_re!(r"^([0-9]+)-([0-9]+)$").captures(value) {
            Some(m) => Ok((m[1].parse().unwrap_or(u64::MAX), m[2].parse().unwrap_or(u64::MAX))),
            None => Err(Error::usage(format!("--lines takes <from>-<to>, 0-based line numbers of body.md: \"{value}\"."))),
        })
        .collect()
}

fn clean_usage() -> Error {
    Error::usage(format!("Usage: {} email clean <node> <email> (--hash <h> --lines <from-to>... | --restore) | email clean <node> --plan -", brand::EXECUTABLE))
}

/// Removes the given lines of an email's text (`hash`: the one they were found with), or with `restore` puts
/// the text back as it was saved.
pub fn email_clean(cx: &Context, node: &str, email: &str, hash: Option<&str>, lines: &[String], restore: bool) -> Result<Value> {
    let (tree, ix) = open(cx, node)?;
    let node = tree.node(ix);
    let mut entry = emails::find_email(node, email)?;
    if restore {
        if hash.is_some() || !lines.is_empty() {
            return Err(clean_usage());
        }
        return Ok(with_node(&node.path, emails::restore_email(&mut entry)?));
    }
    let Some(hash) = hash.filter(|_| !lines.is_empty()) else { return Err(clean_usage()) };
    let mut work = CleanWork { entry, hash: hash.to_string(), ranges: ranges(lines)? };
    Ok(with_node(&node.path, emails::clean_email(&cx.cx(), &mut work)?))
}

/// The same for several emails at once: (email, hash, lines) each. Everything is checked before anything is
/// cut.
pub fn email_clean_plan(cx: &Context, node: &str, plan: &[(String, String, Vec<String>)]) -> Result<Vec<Value>> {
    let (tree, ix) = open(cx, node)?;
    let node = tree.node(ix);
    let mut work = Vec::new();
    for (email, hash, lines) in plan {
        let entry = emails::find_email(node, email)?;
        work.push(CleanWork { entry, hash: hash.clone(), ranges: ranges(lines)? });
    }
    emails::check_clean(&work)?;
    work.iter_mut().map(|w| Ok(with_node(&node.path, emails::clean_email(&cx.cx(), w)?))).collect()
}

/* ---------- the user's folders for emails and attachments ---------- */

pub fn email_folder_list(cx: &Context, node: &str) -> Result<Vec<Value>> {
    let (tree, ix) = open(cx, node)?;
    mail_folders::list_mail_folders(tree.node(ix))
}

pub fn email_folder_add(cx: &Context, node: &str, name: &str) -> Result<Value> {
    let (mut tree, ix) = open(cx, node)?;
    mail_folders::add_mail_folder(&cx.cx(), &mut tree.all[ix], name)
}

pub fn email_folder_rename(cx: &Context, node: &str, name: &str, to: &str) -> Result<Value> {
    let (mut tree, ix) = open(cx, node)?;
    mail_folders::rename_mail_folder(&cx.cx(), &mut tree.all[ix], name, to)
}

pub fn email_folder_remove(cx: &Context, node: &str, name: &str) -> Result<Value> {
    let (mut tree, ix) = open(cx, node)?;
    mail_folders::remove_mail_folder(&cx.cx(), &mut tree.all[ix], name)
}

/// Files emails in a folder of the node, or with `to` none out of any.
pub fn email_move(cx: &Context, node: &str, emails: &[String], to: Option<&str>) -> Result<Value> {
    let (tree, ix) = open(cx, node)?;
    let node = tree.node(ix);
    let mut entries: Vec<EmailEntry> = emails.iter().map(|e| emails::find_email(node, e)).collect::<Result<_>>()?;
    mail_folders::move_emails(node, &mut entries, to)
}

/* ---------- attachments ---------- */

pub fn attachment_list(cx: &Context, node: &str, recursive: bool) -> Result<Vec<Value>> {
    let tree = load_tree(&cx.config.root()?)?;
    let mut rows = Vec::new();
    for ix in scope(&tree, node, recursive)? {
        rows.extend(emails::attachment_rows(tree.node(ix))?);
    }
    Ok(rows)
}

/// Files attachments in a folder, in none (`to` none), or back with their email.
pub fn attachment_move(cx: &Context, node: &str, files: &[String], to: Option<&str>, with_email: bool) -> Result<Value> {
    let (tree, ix) = open(cx, node)?;
    mail_folders::move_attachments(tree.node(ix), files, to, with_email)
}

pub fn attachment_mark(cx: &Context, node: &str, files: &[String], document: bool) -> Result<Value> {
    let (tree, ix) = open(cx, node)?;
    mail_folders::mark_attachments(tree.node(ix), files, document)
}

/// Moves saved attachments to the trash; their email keeps their names.
pub fn attachment_remove(cx: &Context, node: &str, files: &[String], confirmed: bool) -> Result<Value> {
    let (tree, ix) = open(cx, node)?;
    let node = tree.node(ix);
    if !confirmed {
        return Err(Error::usage(format!("This moves {} saved attachment(s) of \"{}\" to the trash. Repeat with --confirm.", files.len(), node.path)));
    }
    let removed = emails::remove_attachments(&cx.cx(), node, files, &trash_home(&tree, ix))?;
    let rows: Vec<Value> = removed.into_iter().map(|r| json!({ "name": r.name, "email": r.email, "movedTo": r.moved_to })).collect();
    Ok(json!({ "node": node.path, "removed": rows }))
}

pub fn attachment_review(cx: &Context, node: &str, recursive: bool) -> Result<Value> {
    let (tree, ix) = open(cx, node)?;
    let mut proposals = Vec::new();
    for ix in if recursive { subtree(&tree, ix) } else { vec![ix] } {
        proposals.extend(attachment_review::review_attachments(tree.node(ix))?);
    }
    let strong = proposals.iter().filter(|p| p["strong"] == json!(true)).count();
    Ok(json!({ "proposals": proposals, "strong": strong }))
}

pub fn attachment_archive(cx: &Context, node: &str, files: &[String], archived: bool) -> Result<Value> {
    let (tree, ix) = open(cx, node)?;
    attachment_review::archive_attachments(&cx.cx(), tree.node(ix), files, archived)
}

pub fn attachment_keep(cx: &Context, node: &str, files: &[String]) -> Result<Value> {
    let (tree, ix) = open(cx, node)?;
    attachment_review::keep_attachments(&cx.cx(), tree.node(ix), files)
}

/* ---------- a node's folder in the mailbox, and the mailbox's folders ---------- */

pub enum Inbox<'a> {
    Show,
    Set(&'a str),
    Clear,
}

/// The node's mailbox folder: shown, set to a folder of the mailbox, or cleared; with `open`, opened in M365Mail.
pub fn email_inbox(cx: &Context, node: &str, change: Inbox, open_it: bool) -> Result<Value> {
    let (mut tree, ix) = open(cx, node)?;
    let node = &mut tree.all[ix];
    let previous = node.data.or_null("mailboxFolder");
    match change {
        Inbox::Show => {}
        Inbox::Clear => {
            node.data.delete("mailboxFolder");
            save_node(&cx.cx(), node)?;
        }
        Inbox::Set(folder) => {
            let path = mailbox_folder::mailbox_folder_path(&mailer(cx)?, folder)?;
            node.data.set("mailboxFolder", json!(path));
            save_node(&cx.cx(), node)?;
        }
    }
    if open_it {
        let Some(folder) = node.data.0.get("mailboxFolder").and_then(Value::as_str).filter(|f| !f.is_empty()).map(str::to_string) else {
            return Err(Error::usage(format!("\"{}\" has no mailbox folder to open.", node.path)));
        };
        mailer(cx)?.raw(&["open".to_string(), "folder".to_string(), folder])?;
    }
    Ok(json!({ "id": node.data.id(), "path": node.path, "mailboxFolder": node.data.or_null("mailboxFolder"), "previous": previous, "opened": open_it }))
}

/// Moves into the node's mailbox folder the messages of its saved emails that are elsewhere; without `confirm`
/// it only lists them. `only`: the keys of the emails to move.
pub fn email_gather(cx: &Context, node: &str, confirm: bool, only: Option<&[String]>, progress: mailbox_folder::Progress) -> Result<Value> {
    let (tree, ix) = open(cx, node)?;
    mailbox_folder::gather_mail(&mailer(cx)?, tree.node(ix), confirm, progress, only)
}

/// Saves into the node the messages of its mailbox folder that it does not hold; without `confirm` it only
/// lists them.
pub fn email_collect(cx: &Context, node: &str, confirm: bool, attachments: bool, progress: mailbox_folder::Progress) -> Result<Value> {
    let (tree, ix) = open(cx, node)?;
    let mail = mailer(cx)?;
    let mut held = Vec::new();
    for under in subtree(&tree, ix) {
        held.extend(emails::read_emails(tree.node(under))?);
    }
    mailbox_folder::collect_mail(&cx.cx(), &mail, tree.node(ix), &held, confirm, attachments, progress)
}

pub fn mailbox_mkdir(cx: &Context, folder: &str) -> Result<Value> {
    mailbox_folder::make_mailbox_folder(&mailer(cx)?, folder)
}

/// `to` none: to the top level.
pub fn mailbox_move(cx: &Context, folder: &str, to: Option<&str>, confirm: bool) -> Result<Value> {
    let mail = mailer(cx)?;
    let mut tree = load_tree(&cx.config.root()?)?;
    mailbox_folder::move_mailbox_folder(&cx.cx(), &mail, &mut tree, folder, to, confirm)
}

pub fn mailbox_rename(cx: &Context, folder: &str, name: &str, confirm: bool) -> Result<Value> {
    let mail = mailer(cx)?;
    let mut tree = load_tree(&cx.config.root()?)?;
    mailbox_folder::rename_mailbox_folder(&cx.cx(), &mail, &mut tree, folder, name, confirm)
}

/* ---------- writing and sending ---------- */

/// A new email with documents of the node attached, as a draft for the user to finish and send; never sent
/// here. A document is named by its name in the node, or by its full path when it is one of a node under it.
pub fn doc_mail(cx: &Context, node: &str, names: &[String], recipients: &[String], subject: Option<&str>, open_it: bool) -> Result<Value> {
    let (tree, ix) = open(cx, node)?;
    let node = tree.node(ix);
    let mut inside = Vec::new();
    for under in subtree(&tree, ix) {
        inside.extend(read_documents(tree.node(under))?);
    }
    let mut documents = Vec::new();
    for name in names {
        if !crate::paths::is_absolute(name) {
            documents.push(find_document(node, name)?);
            continue;
        }
        match inside.iter().find(|d| d.file == *name) {
            Some(found) => documents.push(found.clone()),
            None => return Err(Error::not_found(format!("\"{name}\" is not a document of \"{}\" or of a node under it.", node.path))),
        }
    }
    let subject = match subject {
        Some(subject) => subject.to_string(),
        None => documents.iter().map(|d| js_re!(r"\.[^.]+$").replace(&d.name, "").into_owned()).collect::<Vec<_>>().join(", "),
    };
    let files: Vec<String> = documents.iter().map(|d| d.file.clone()).collect();
    emails::draft_with_files(&mailer(cx)?, &files, recipients, &subject, open_it)
}

/// `of`: for a reply, a reply to all or a forward, the kind and the email it is made of (a saved email's key,
/// or a message id); more than one is refused.
pub fn mail_draft(cx: &Context, node: &str, of: &[(&str, &str)], options: &dyn Fn() -> Result<DraftOptions>, open_it: bool) -> Result<Value> {
    let (mut tree, ix) = open(cx, node)?;
    if of.len() > 1 {
        return Err(Error::usage("Give one of --reply, --reply-all and --forward."));
    }
    let mail = mailer(cx)?;
    let (kind, of) = of.first().map(|(kind, of)| (*kind, Some(*of))).unwrap_or(("new", None));
    outgoing::make_draft(&cx.cx(), &mail, &mut tree.all[ix], kind, of, &options()?, open_it)
}

pub fn mail_list(cx: &Context, node: &str) -> Result<Vec<Value>> {
    let (tree, ix) = open(cx, node)?;
    Ok(outgoing::list_drafts(tree.node(ix)))
}

pub fn mail_show(cx: &Context, node: &str, draft: &str) -> Result<Value> {
    let mail = mailer(cx)?;
    let (tree, ix) = open(cx, node)?;
    outgoing::show_draft(&mail, tree.node(ix), draft)
}

pub fn mail_update(cx: &Context, node: &str, draft: &str, options: &dyn Fn() -> Result<DraftOptions>, detach: &[String]) -> Result<Value> {
    let mail = mailer(cx)?;
    let (mut tree, ix) = open(cx, node)?;
    outgoing::update_draft(&cx.cx(), &mail, &mut tree.all[ix], draft, &options()?, detach)
}

pub fn mail_open(cx: &Context, node: &str, draft: &str) -> Result<Value> {
    let mail = mailer(cx)?;
    let (tree, ix) = open(cx, node)?;
    outgoing::open_draft(&mail, tree.node(ix), draft)
}

/// Sends a draft made from the node: only with `confirm`, and only when it is still what `hash` was shown for.
pub fn mail_send(cx: &Context, node: &str, draft: &str, hash: Option<&str>, confirm: bool) -> Result<Value> {
    let mail = mailer(cx)?;
    let (mut tree, ix) = open(cx, node)?;
    outgoing::send_draft(&cx.cx(), &mail, &mut tree.all[ix], draft, hash, confirm)
}
