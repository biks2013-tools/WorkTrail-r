//! One entry per command: its arguments are read as upstream's handler reads them (src/main.ts), and one
//! operation of the core is called. A command of the table that is not here answers `not-ported`.

use crate::Reply;
use crate::args::Values;
use serde::Serialize;
use std::io::Read;
use worktrail_core::config::Config;
use worktrail_core::ops::{Context, decks, documents, files, mail, meetings, settings, trash, tree, web, workstreams};
use worktrail_core::{Error, brand, parse_kind};

type Result<T> = std::result::Result<T, Error>;

fn json(value: impl Serialize) -> Result<Reply> {
    Ok(Reply::Json(serde_json::to_value(value).map_err(|e| Error::internal(e.to_string()))?))
}

/// Upstream's `args(call, usage, min, max)`.
fn args<'a>(rest: &'a [String], usage: &str, min: usize, max: usize) -> Result<&'a [String]> {
    if rest.len() < min || rest.len() > max {
        return Err(Error::usage(format!("Usage: {} {usage}", brand::EXECUTABLE)));
    }
    Ok(rest)
}

/// JavaScript's `Number(text)`, for what a whole number can be written as.
fn number(text: &str) -> f64 {
    let text = text.trim();
    let radix = |digits: &str, radix: u32| u64::from_str_radix(digits, radix).map(|n| n as f64).unwrap_or(f64::NAN);
    match text.get(..2).map(str::to_ascii_lowercase).as_deref() {
        _ if text.is_empty() => 0.0,
        Some("0x") => radix(&text[2..], 16),
        Some("0o") => radix(&text[2..], 8),
        Some("0b") => radix(&text[2..], 2),
        _ if text.chars().all(|c| c.is_ascii_digit() || "+-.eE".contains(c)) => text.parse().unwrap_or(f64::NAN),
        _ => f64::NAN,
    }
}

/// Upstream's `whole(values, name, otherwise, min)`.
fn whole(values: &Values, name: &str, otherwise: u64, min: u64) -> Result<u64> {
    match values.text(name) {
        None => Ok(otherwise),
        Some(text) => match number(text) {
            n if n.fract() == 0.0 && n.is_finite() && n >= min as f64 => Ok(n as u64),
            _ => Err(Error::usage(format!("--{name} must be a whole number, {min} or more."))),
        },
    }
}

/// `--depth`: a whole number, 1 or more; not given means every level.
fn depth(values: &Values) -> Result<u64> {
    whole(values, "depth", u64::MAX, 1)
}

/// What the call in progress on this thread was given in place of the process's own state (`Engine::call`).
#[derive(Default)]
struct Io {
    cwd: String,
    /// None: nothing was given; Some(None): the process's standard input; Some(Some(text)): this text.
    input: Option<Option<String>>,
    program: Option<String>,
    progress: Option<crate::Progress>,
}

thread_local! {
    static IO: std::cell::RefCell<Io> = std::cell::RefCell::new(Io::default());
}

/// Runs one call with what it was given, and leaves nothing of it behind, also when the call panics.
pub fn with_io<T>(engine: &crate::Engine, given: &crate::Given, call: impl FnOnce() -> T) -> T {
    struct Clear;
    impl Drop for Clear {
        fn drop(&mut self) {
            IO.with(|io| *io.borrow_mut() = Io::default());
        }
    }
    IO.with(|io| {
        *io.borrow_mut() = Io { cwd: engine.cwd.clone(), input: match given.input { crate::Input::Nothing => None, crate::Input::Process => Some(None), crate::Input::Text(text) => Some(Some(text.to_string())) }, program: engine.program.clone(), progress: given.progress.clone() };
    });
    let _clear = Clear;
    call()
}

/// A path as `path.resolve` gives it: absolute, from the working folder, without "." and "..".
fn resolve(path: &str) -> Result<String> {
    let joined = if std::path::Path::new(path).is_absolute() { std::path::PathBuf::from(path) } else { std::path::PathBuf::from(IO.with(|io| io.borrow().cwd.clone())).join(path) };
    let mut out = std::path::PathBuf::new();
    for part in joined.components() {
        match part {
            std::path::Component::CurDir => {}
            std::path::Component::ParentDir => {
                out.pop();
            }
            other => out.push(other),
        }
    }
    Ok(out.to_string_lossy().into_owned())
}

/// What a command was handed as JSON: a file, or "-" for the standard input.
fn given_json(source: &str, command: &str) -> Result<serde_json::Value> {
    if source != "-" && !std::path::Path::new(source).exists() {
        return Err(Error::not_found(format!("There is no file {source}.")));
    }
    let text = if source == "-" { read_stdin() } else { std::fs::read(source).map(|bytes| String::from_utf8_lossy(&bytes).into_owned()).map_err(Error::from) };
    text.ok().and_then(|text| serde_json::from_str(&text).ok()).ok_or_else(|| Error::usage(format!("{command}: the file is not JSON.")))
}

fn read_stdin() -> Result<String> {
    match IO.with(|io| io.borrow().input.clone()) {
        Some(Some(given)) => return Ok(given),
        Some(None) => {}
        None => return Err(Error::usage("The command was given \"-\" and no input to read.")),
    }
    let mut bytes = Vec::new();
    std::io::stdin().read_to_end(&mut bytes)?;
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

/// Upstream's `promptLevel`: the level a `prompt` command is about (none: the application's, with --app) and the
/// arguments after it.
fn prompt_level<'a>(rest: &'a [String], values: &Values, usage: &str, more: usize) -> Result<(Option<&'a str>, &'a [String])> {
    let app = values.flag("app");
    if rest.len() != more + usize::from(!app) {
        return Err(Error::usage(format!("Usage: {} {usage}", brand::EXECUTABLE)));
    }
    Ok(if app { (None, rest) } else { (Some(rest[0].as_str()), &rest[1..]) })
}

/// Upstream's `draftOptions`: what a draft holds, as the options give it; a body of "-" is read from stdin.
fn draft_options(values: &Values) -> Result<mail::DraftOptions> {
    let text = match values.text("body") {
        Some("-") => Some(read_stdin()?),
        other => other.map(str::to_string),
    };
    Ok(mail::DraftOptions { to: values.list("recipient"), cc: values.list("cc"), bcc: values.list("bcc"), subject: values.text("subject").map(str::to_string), text, attach: values.list("attach") })
}

/// Each step forward of a long command, told to whoever listens to this call.
fn progress(shown: bool, step: &str, done: usize, total: usize) {
    if !shown {
        return;
    }
    // The listener is taken out of the cell before it is called: it may ask for nothing of this thread's call.
    let listener = IO.with(|io| io.borrow().progress.clone());
    if let Some(listener) = listener {
        listener(step, done, total);
    }
}

pub fn run(name: &str, rest: &[String], values: &Values, config: &Config) -> Result<Reply> {
    let cx = Context::system(config).with_mail(&worktrail_platform::ProcessMail).with_machine(&worktrail_platform::Machine, &worktrail_platform::Machine, &worktrail_platform::Machine);
    // This program's own path: what the assistant runs when it uses the command line.
    let cx = cx.with_programs(&worktrail_platform::SystemPrograms, IO.with(|io| io.borrow().program.clone()));
    let cx = cx.with_web(&worktrail_platform::SystemWeb);
    match name {
        "init" => {
            args(rest, "init", 0, 0)?;
            json(tree::init(&cx)?)
        }
        "tree" => {
            let at = args(rest, "tree [<node>] [--depth <n>] [--json]", 0, 1)?.first().map(String::as_str);
            let depth = depth(values)?;
            if values.flag("json") { json(tree::tree(&cx, at, depth)?) } else { Ok(Reply::Text(tree::tree_as_text(&cx, at, depth)?)) }
        }
        "scan" => {
            let folder = args(rest, "scan [<folder>] [--depth <n>]", 0, 1)?.first();
            let depth = depth(values)?;
            match folder {
                Some(folder) => json(tree::scan(&cx, Some(&resolve(folder)?), depth)?),
                None => json(tree::scan(&cx, None, depth)?),
            }
        }
        "adopt" => {
            args(rest, "adopt --node <path>=<kind>...", 0, 0)?;
            let mut chosen = Vec::new();
            for text in values.list("node") {
                match text.rfind('=') {
                    Some(eq) if eq > 0 => chosen.push((text[..eq].to_string(), parse_kind(Some(&text[eq + 1..]))?)),
                    _ => return Err(Error::usage(format!("--node needs <path>=<kind>, got \"{text}\"."))),
                }
            }
            json(tree::adopt(&cx, chosen)?)
        }
        "refresh" => {
            let at = args(rest, "refresh [<node>] [--dry-run]", 0, 1)?.first().map(String::as_str);
            json(tree::refresh(&cx, at, values.flag("dry-run"))?)
        }
        "top add" => {
            let folders = args(rest, "top add <folder>... --kind folder|project|topic", 1, 200)?;
            let folders = folders.iter().map(|f| resolve(f)).collect::<Result<Vec<_>>>()?;
            json(tree::top_add(&cx, &folders, parse_kind(values.text("kind"))?)?)
        }
        "top remove" => json(tree::top_remove(&cx, &args(rest, "top remove <node>", 1, 1)?[0])?),
        "top list" => {
            args(rest, "top list", 0, 0)?;
            json(tree::top_list(&cx)?)
        }
        "node add" => {
            let a = args(rest, "node add <parent> <title> --kind folder|project|topic [--status <text>] [--tag <t>]...", 2, 2)?;
            let kind = parse_kind(values.text("kind"))?;
            json(tree::node_add(&cx, &a[0], &a[1], kind, values.text("status"), &values.list("tag"))?)
        }
        "node show" => json(tree::node_show(&cx, &args(rest, "node show <node>", 1, 1)?[0])?),
        "node set" => {
            let a = args(rest, "node set <node> [--title <t>] [--kind <k>] [--status <text>] [--tag <t>]... [--untag <t>]...", 1, 1)?;
            let change = tree::NodeChange {
                title: values.text("title").map(str::to_string),
                kind: match values.text("kind") {
                    Some(kind) => Some(parse_kind(Some(kind))?),
                    None => None,
                },
                status: values.text("status").map(str::to_string),
                tags: values.list("tag"),
                untags: values.list("untag"),
            };
            json(tree::node_set(&cx, &a[0], change)?)
        }
        "node rename" => {
            let a = args(rest, "node rename <node> <new-title>", 2, 2)?;
            json(tree::node_rename(&cx, &a[0], &a[1])?)
        }
        "node move" => {
            let a = args(rest, "node move <node> <new-parent>", 2, 2)?;
            json(tree::node_move(&cx, &a[0], &a[1])?)
        }
        "node remove" => json(tree::node_remove(&cx, &args(rest, "node remove <node> --confirm", 1, 1)?[0], values.flag("confirm"))?),
        "node release" => json(tree::node_release(&cx, &args(rest, "node release <node>", 1, 1)?[0])?),
        "node hide" => json(tree::node_hide(&cx, &args(rest, "node hide <node>", 1, 1)?[0])?),
        "node unhide" => json(tree::node_unhide(&cx, &args(rest, "node unhide <node>", 1, 1)?[0])?),
        "node archive" => json(tree::node_archive(&cx, &args(rest, "node archive <node>", 1, 1)?[0])?),
        "node unarchive" => json(tree::node_unarchive(&cx, &args(rest, "node unarchive <node>", 1, 1)?[0])?),
        "node order" => {
            let a = args(rest, "node order <parent>|/ [<child>...]", 1, 5000)?;
            json(tree::node_order(&cx, &a[0], &a[1..])?)
        }
        "note add" => {
            let a = args(rest, "note add <node> <text>|-", 2, 2)?;
            let text = if a[1] == "-" { read_stdin()? } else { a[1].clone() };
            json(tree::note_add(&cx, &a[0], &text)?)
        }
        "note show" => json(tree::note_show(&cx, &args(rest, "note show <node>", 1, 1)?[0])?),
        "ref add" => {
            let a = args(rest, "ref add <from> <to> [--note <text>]", 2, 2)?;
            json(tree::ref_add(&cx, &a[0], &a[1], values.text("note"))?)
        }
        "ref remove" => {
            let a = args(rest, "ref remove <from> <to>", 2, 2)?;
            json(tree::ref_remove(&cx, &a[0], &a[1])?)
        }
        "ref list" => json(tree::ref_list(&cx, &args(rest, "ref list <node>", 1, 1)?[0])?),
        "file list" => json(files::file_list(&cx, &args(rest, "file list <node> [--recursive]", 1, 1)?[0], values.flag("recursive"))?),
        "file mark" => {
            let a = args(rest, "file mark <node> <path>... --as document|meeting|email|attachment|none", 2, 5000)?;
            json(files::file_mark(&cx, &a[0], &a[1..], values.text("as"))?)
        }
        "file hide" => {
            let a = args(rest, "file hide <node> <path>...", 2, 5000)?;
            json(files::file_hide(&cx, &a[0], &a[1..])?)
        }
        "file unhide" => {
            let a = args(rest, "file unhide <node> <path>...", 2, 5000)?;
            json(files::file_unhide(&cx, &a[0], &a[1..])?)
        }
        "annotate" => {
            let a = args(rest, "annotate <node> <path> <text>", 3, 3)?;
            json(files::annotate(&cx, &a[0], &a[1], &a[2])?)
        }
        "file add" => {
            let a = args(rest, "file add <node> <source>... [--to <folder>] [--keep-both]", 2, 5000)?;
            json(files::file_add(&cx, &a[0], &a[1..], values.text("to"), values.flag("keep-both"))?)
        }
        "file mkdir" => {
            let a = args(rest, "file mkdir <node> <path>", 2, 2)?;
            json(files::file_mkdir(&cx, &a[0], &a[1])?)
        }
        "file move" => {
            let a = args(rest, "file move <node> <path>... --to <folder>", 2, 5000)?;
            json(files::file_move(&cx, &a[0], &a[1..], values.text("to"))?)
        }
        "attachment copy" => {
            let a = args(rest, "attachment copy <node> <file>... --to <folder>", 2, 5000)?;
            json(files::attachment_copy(&cx, &a[0], &a[1..], values.text("to"))?)
        }
        "file rename" => {
            let a = args(rest, "file rename <node> <path> <new-name>", 3, 3)?;
            json(files::file_rename(&cx, &a[0], &a[1], &a[2])?)
        }
        "file remove" => {
            let a = args(rest, "file remove <node> <path>... --confirm", 2, 5000)?;
            json(files::file_remove(&cx, &a[0], &a[1..], values.flag("confirm"))?)
        }
        "file zip" => {
            let a = args(rest, "file zip <node> <path>... --to <file.zip>", 2, 5000)?;
            json(files::file_zip(&cx, &a[0], &a[1..], values.text("to"))?)
        }
        "file unzip" => {
            let a = args(rest, "file unzip <node> <path> [--to <folder>] [--list]", 2, 2)?;
            // Upstream finds the node before it looks at the options.
            files::node_must_exist(&cx, &a[0])?;
            if values.flag("list") {
                if values.get("to").is_some() {
                    return Err(Error::usage("--list and --to do not go together."));
                }
                return json(files::file_unzip_list(&cx, &a[0], &a[1])?);
            }
            json(files::file_unzip(&cx, &a[0], &a[1], values.text("to"))?)
        }
        "file show" => {
            let a = args(rest, "file show <node> <path> [--offset <n>] [--limit <n>]", 2, 2)?;
            files::node_must_exist(&cx, &a[0])?;
            let offset = whole(values, "offset", 0, 0)?;
            let limit = match values.text("limit") {
                None => None,
                Some(_) => Some(whole(values, "limit", 0, 1)?),
            };
            json(files::file_show(&cx, &a[0], &a[1], offset, limit)?)
        }
        "email search" => {
            let a = args(rest, "email search <text> [--top <n>] [--not-in <node>] [--after <yyyy-MM-dd>]", 1, 1)?;
            let top = match values.text("top") {
                None => None,
                Some(top) => match top.parse::<u64>() {
                    Ok(n) if top.bytes().all(|b| b.is_ascii_digit()) && !top.starts_with('0') && n <= 5000 => Some(n),
                    _ => return Err(Error::usage("--top must be a whole number from 1 to 5000.")),
                },
            };
            json(mail::email_search(&cx, &a[0], top, values.text("not-in"), values.text("after"))?)
        }
        "email checked" => {
            let a = args(rest, "email checked <node> [--at <time>]", 1, 1)?;
            json(mail::email_checked(&cx, &a[0], values.text("at"))?)
        }
        "email inbox" => {
            let a = args(rest, "email inbox <node> [--set <folder> | --clear] [--open]", 1, 1)?;
            files::node_must_exist(&cx, &a[0])?;
            let change = match (values.text("set"), values.flag("clear")) {
                (Some(_), true) => return Err(Error::usage("--set and --clear cannot be used together.")),
                (Some(folder), false) => mail::Inbox::Set(folder),
                (None, true) => mail::Inbox::Clear,
                (None, false) => mail::Inbox::Show,
            };
            json(mail::email_inbox(&cx, &a[0], change, values.flag("open"))?)
        }
        "email folders" => {
            args(rest, "email folders [--match <text>]", 0, 0)?;
            json(mail::email_folders(&cx, values.text("match"))?)
        }
        "mailbox mkdir" => {
            let a = args(rest, "mailbox mkdir <folder>", 1, 1)?;
            json(mail::mailbox_mkdir(&cx, &a[0])?)
        }
        "mailbox move" => {
            let a = args(rest, "mailbox move <folder> (--to <folder> | --top-level) [--confirm]", 1, 1)?;
            let (to, top) = (values.text("to"), values.flag("top-level"));
            if to.is_none() != top {
                return Err(Error::usage("Give one of --to <folder> or --top-level."));
            }
            json(mail::mailbox_move(&cx, &a[0], if top { None } else { to }, values.flag("confirm"))?)
        }
        "mailbox rename" => {
            let a = args(rest, "mailbox rename <folder> <new name> [--confirm]", 2, 2)?;
            json(mail::mailbox_rename(&cx, &a[0], &a[1], values.flag("confirm"))?)
        }
        "email gather" => {
            let a = args(rest, "email gather <node> [--confirm] [--only <email key>]... [--progress]", 1, 1)?;
            let only = values.list("only");
            let shown = values.flag("progress");
            json(mail::email_gather(&cx, &a[0], values.flag("confirm"), if only.is_empty() { None } else { Some(&only) }, &mut |step, done, total| progress(shown, step, done, total))?)
        }
        "email collect" => {
            let a = args(rest, "email collect <node> [--confirm] [--no-attachments] [--progress]", 1, 1)?;
            let shown = values.flag("progress");
            json(mail::email_collect(&cx, &a[0], values.flag("confirm"), !values.flag("no-attachments"), &mut |step, done, total| progress(shown, step, done, total))?)
        }
        "email peek" => {
            let a = args(rest, "email peek <message-id>", 1, 1)?;
            json(mail::email_peek(&cx, &a[0])?)
        }
        "email add" => {
            let a = args(rest, "email add <node> <message-id> [--thread] [--no-attachments] [--attachment <name-or-id>]... [--note <text>]", 2, 2)?;
            json(mail::email_add(&cx, &a[0], &a[1], values.flag("thread"), !values.flag("no-attachments"), &values.list("attachment"), values.text("note"))?)
        }
        "email list" => {
            let a = args(rest, "email list <node> [--recursive] [--preview]", 1, 1)?;
            json(mail::email_list(&cx, &a[0], values.flag("recursive"), values.flag("preview"))?)
        }
        "email show" => {
            let a = args(rest, "email show <node> <email>", 2, 2)?;
            json(mail::email_show(&cx, &a[0], &a[1])?)
        }
        "email disclaimers" => {
            let a = args(rest, "email disclaimers <node> <email>...", 2, usize::MAX)?;
            json(mail::email_disclaimers(&cx, &a[0], &a[1..])?)
        }
        "email clean" => {
            let usage = "email clean <node> <email> (--hash <h> --lines <from-to>... | --restore) | email clean <node> --plan -";
            if let Some(plan) = values.text("plan") {
                let a = args(rest, usage, 1, 1)?;
                if plan != "-" {
                    return Err(Error::usage("--plan takes - (the plan is read from stdin)."));
                }
                let items: serde_json::Value = serde_json::from_str(&read_stdin()?).map_err(|_| Error::usage("The plan on stdin is not JSON."))?;
                let item = |i: &serde_json::Value| -> Option<(String, String, Vec<String>)> {
                    let lines = i.get("lines")?.as_array().filter(|lines| !lines.is_empty())?;
                    Some((i.get("email")?.as_str()?.to_string(), i.get("hash")?.as_str()?.to_string(), lines.iter().map(|l| l.as_str().map(str::to_string)).collect::<Option<Vec<_>>>()?))
                };
                let Some(plan) = items.as_array().and_then(|all| all.iter().map(item).collect::<Option<Vec<_>>>()) else {
                    return Err(Error::usage("The plan must be a JSON array of {\"email\", \"hash\", \"lines\": [\"<from>-<to>\"...]}."));
                };
                return json(mail::email_clean_plan(&cx, &a[0], &plan)?);
            }
            let a = args(rest, usage, 2, 2)?;
            json(mail::email_clean(&cx, &a[0], &a[1], values.text("hash"), &values.list("lines"), values.flag("restore"))?)
        }
        "email folder list" => {
            let a = args(rest, "email folder list <node>", 1, 1)?;
            json(mail::email_folder_list(&cx, &a[0])?)
        }
        "email folder add" => {
            let a = args(rest, "email folder add <node> <name>", 2, 2)?;
            json(mail::email_folder_add(&cx, &a[0], &a[1])?)
        }
        "email folder rename" => {
            let a = args(rest, "email folder rename <node> <name> <new>", 3, 3)?;
            json(mail::email_folder_rename(&cx, &a[0], &a[1], &a[2])?)
        }
        "email folder remove" => {
            let a = args(rest, "email folder remove <node> <name>", 2, 2)?;
            json(mail::email_folder_remove(&cx, &a[0], &a[1])?)
        }
        "email move" => {
            let usage = "email move <node> <email>... (--to <folder> | --out)";
            let a = args(rest, usage, 2, usize::MAX)?;
            let to = values.text("to");
            if to.is_none() != values.flag("out") {
                return Err(Error::usage(format!("Usage: {} {usage}", brand::EXECUTABLE)));
            }
            json(mail::email_move(&cx, &a[0], &a[1..], to)?)
        }
        "email hide" | "email unhide" => {
            let a = args(rest, &format!("{name} <node> <email>..."), 2, 5000)?;
            json(mail::email_hide(&cx, &a[0], &a[1..], name == "email hide")?)
        }
        "email remove" => {
            let a = args(rest, "email remove <node> <email> --confirm", 2, 2)?;
            json(mail::email_remove(&cx, &a[0], &a[1], values.flag("confirm"))?)
        }
        "attachment move" => {
            let usage = "attachment move <node> <file>... (--to <folder> | --out | --with-email)";
            let a = args(rest, usage, 2, usize::MAX)?;
            let to = values.text("to");
            if usize::from(to.is_some()) + usize::from(values.flag("out")) + usize::from(values.flag("with-email")) != 1 {
                return Err(Error::usage(format!("Usage: {} {usage}", brand::EXECUTABLE)));
            }
            json(mail::attachment_move(&cx, &a[0], &a[1..], to, values.flag("with-email"))?)
        }
        "attachment mark" => {
            let a = args(rest, "attachment mark <node> <file>... --as document|none", 2, usize::MAX)?;
            let document = match values.text("as") {
                Some("document") => true,
                Some("none") => false,
                _ => return Err(Error::usage("--as must be document or none.")),
            };
            json(mail::attachment_mark(&cx, &a[0], &a[1..], document)?)
        }
        "attachment remove" => {
            let a = args(rest, "attachment remove <node> <file>... --confirm", 2, 5000)?;
            json(mail::attachment_remove(&cx, &a[0], &a[1..], values.flag("confirm"))?)
        }
        "attachment review" => {
            let a = args(rest, "attachment review <node> [--recursive]", 1, 1)?;
            json(mail::attachment_review(&cx, &a[0], values.flag("recursive"))?)
        }
        "attachment archive" | "attachment unarchive" => {
            let a = args(rest, &format!("{name} <node> <file>..."), 2, 5000)?;
            json(mail::attachment_archive(&cx, &a[0], &a[1..], name == "attachment archive")?)
        }
        "attachment keep" => {
            let a = args(rest, "attachment keep <node> <file>...", 2, 5000)?;
            json(mail::attachment_keep(&cx, &a[0], &a[1..])?)
        }
        "attachment list" => {
            let a = args(rest, "attachment list <node> [--recursive]", 1, 1)?;
            json(mail::attachment_list(&cx, &a[0], values.flag("recursive"))?)
        }
        "doc mail" => {
            let a = args(rest, "doc mail <node> <name>|<path>... [--recipient <a>]... [--subject <s>] [--no-open]", 2, 50)?;
            json(mail::doc_mail(&cx, &a[0], &a[1..], &values.list("recipient"), values.text("subject"), !values.flag("no-open"))?)
        }
        "mail draft" => {
            let a = args(rest, "mail draft <node> [--reply <email>|--reply-all <email>|--forward <email>] [--recipient <a>]... [--subject <s>] [--body <text>|-] [--attach <file>]... [--open]", 1, 1)?;
            let of: Vec<(&str, &str)> = ["reply", "reply-all", "forward"].into_iter().filter_map(|kind| Some((kind, values.text(kind)?))).collect();
            json(mail::mail_draft(&cx, &a[0], &of, &|| draft_options(values), values.flag("open"))?)
        }
        "mail list" => {
            let a = args(rest, "mail list <node>", 1, 1)?;
            json(mail::mail_list(&cx, &a[0])?)
        }
        "mail show" => {
            let a = args(rest, "mail show <node> <draft>", 2, 2)?;
            json(mail::mail_show(&cx, &a[0], &a[1])?)
        }
        "mail update" => {
            let a = args(rest, "mail update <node> <draft> [--recipient <a>]... [--cc <a>]... [--bcc <a>]... [--subject <s>] [--body <text>|-] [--attach <file>]... [--detach <name>]...", 2, 2)?;
            json(mail::mail_update(&cx, &a[0], &a[1], &|| draft_options(values), &values.list("detach"))?)
        }
        "mail open" => {
            let a = args(rest, "mail open <node> <draft>", 2, 2)?;
            json(mail::mail_open(&cx, &a[0], &a[1])?)
        }
        "mail send" => {
            let a = args(rest, "mail send <node> <draft> --hash <hash> --confirm", 2, 2)?;
            json(mail::mail_send(&cx, &a[0], &a[1], values.text("hash"), values.flag("confirm"))?)
        }
        "work write" => {
            let a = args(rest, "work write <node> <task> <name> <file>|- [--overwrite]", 4, 4)?;
            let content = || {
                if a[3] == "-" {
                    // Upstream reads the input as text.
                    return Ok(read_stdin()?.into_bytes());
                }
                if !std::path::Path::new(&a[3]).exists() {
                    return Err(Error::not_found(format!("There is no file {}.", a[3])));
                }
                Ok(std::fs::read(&a[3])?)
            };
            json(files::work_write(&cx, &a[0], &a[1], &a[2], content, values.flag("overwrite"))?)
        }
        "work list" => json(files::work_list(&cx, &args(rest, "work list <node>", 1, 1)?[0])?),
        "work clear" => {
            let a = args(rest, "work clear <node> <task>", 2, 2)?;
            json(files::work_clear(&cx, &a[0], &a[1])?)
        }
        "doc write" => {
            let a = args(rest, "doc write <node> <name> <file>|- [--overwrite] [--folder <folder>]", 3, 3)?;
            let source = if a[2] == "-" { documents::TextSource::Text(&read_stdin) } else { documents::TextSource::File(&a[2]) };
            json(documents::doc_write(&cx, &a[0], &a[1], source, values.flag("overwrite"), values.text("folder"))?)
        }
        "doc make" => {
            let a = args(rest, "doc make <node> <name> <file>|- [--overwrite] [--folder <folder>]", 3, 3)?;
            let source = if a[2] == "-" { documents::TextSource::Text(&read_stdin) } else { documents::TextSource::File(&a[2]) };
            json(documents::doc_make(&cx, &a[0], &a[1], source, values.flag("overwrite"), values.text("folder"))?)
        }
        "doc new" => {
            let a = args(rest, "doc new <node> <name> [--folder <folder>]", 2, 2)?;
            json(documents::doc_new(&cx, &a[0], &a[1], values.text("folder"))?)
        }
        "doc version changes" => {
            let a = args(rest, "doc version changes <node> <name> [--against <name>] [--pages <n,n-m,…>] [--removed <n,n-m,…>] [--pictures] [--pair <n>:<m>]", 2, 2)?;
            let asked = documents::ChangesAsked { against: values.text("against"), pages: values.text("pages"), removed: values.text("removed"), pictures: values.flag("pictures"), pair: values.text("pair") };
            json(documents::doc_version_changes(&cx, &a[0], &a[1], &asked)?)
        }
        "file render" => json(files::file_render(&cx, &args(rest, "file render <file>", 1, 1)?[0])?),
        "file pictures" => {
            let a = args(rest, "file pictures <node> <path> [--pages <n,n-m,…>] [--save | --work <task>] [--overwrite]", 2, 2)?;
            json(files::file_pictures(&cx, &a[0], &a[1], values.text("pages"), values.flag("save"), values.text("work"), values.flag("overwrite"))?)
        }
        "doc add" => {
            let a = args(rest, "doc add <node> <source>... [--folder <folder>] [--keep-both]", 2, 5000)?;
            json(documents::doc_add(&cx, &a[0], &a[1..], values.text("folder"), values.flag("keep-both"))?)
        }
        "doc list" => json(documents::doc_list(&cx, &args(rest, "doc list <node> [--recursive]", 1, 1)?[0], values.flag("recursive"))?),
        "doc show" => {
            let a = args(rest, "doc show <node> <name>", 2, 2)?;
            json(documents::doc_show(&cx, &a[0], &a[1])?)
        }
        "doc folder list" => json(documents::doc_folder_list(&cx, &args(rest, "doc folder list <node>", 1, 1)?[0])?),
        "doc folder add" => {
            let a = args(rest, "doc folder add <node> <path>", 2, 2)?;
            json(documents::doc_folder_add(&cx, &a[0], &a[1])?)
        }
        "doc folder rename" => {
            let a = args(rest, "doc folder rename <node> <folder> <new-name>", 3, 3)?;
            json(documents::doc_folder_rename(&cx, &a[0], &a[1], &a[2])?)
        }
        "doc folder remove" => {
            let a = args(rest, "doc folder remove <node> <folder>", 2, 2)?;
            json(documents::doc_folder_remove(&cx, &a[0], &a[1])?)
        }
        "doc move" => {
            let a = args(rest, "doc move <node> <name>... (--to <folder> | --out)", 2, 5000)?;
            json(documents::doc_move(&cx, &a[0], &a[1..], values.text("to"), values.flag("out"))?)
        }
        "doc version list" => json(documents::doc_version_list(&cx, &args(rest, "doc version list <node>", 1, 1)?[0])?),
        "doc version link" => {
            let a = args(rest, "doc version link <node> <earlier> <later>...", 3, 500)?;
            json(documents::doc_version_link(&cx, &a[0], &a[1..])?)
        }
        "doc version unlink" => {
            let a = args(rest, "doc version unlink <node> <name>...", 2, 500)?;
            json(documents::doc_version_unlink(&cx, &a[0], &a[1..])?)
        }
        "doc archive" | "doc unarchive" => {
            let archived = name == "doc archive";
            let a = args(rest, &format!("doc {} <node> <name>|<path>...", if archived { "archive" } else { "unarchive" }), 2, 5000)?;
            json(documents::doc_history(&cx, &a[0], &a[1..], archived)?)
        }
        "doc rename" => {
            let a = args(rest, "doc rename <node> <name> <new-name>", 3, 3)?;
            json(documents::doc_rename(&cx, &a[0], &a[1], &a[2])?)
        }
        "doc remove" => {
            let a = args(rest, "doc remove <node> <name>... --confirm", 2, usize::MAX)?;
            json(documents::doc_remove(&cx, &a[0], &a[1..], values.flag("confirm"))?)
        }
        "trash list" => {
            args(rest, "trash list", 0, 0)?;
            json(trash::list(&cx)?)
        }
        "trash restore" => json(trash::restore(&cx, &args(rest, "trash restore <item> [--to <folder>]", 1, 1)?[0], values.text("to"))?),
        "trash delete" => json(trash::delete(&cx, args(rest, "trash delete <item>... --confirm", 1, usize::MAX)?, values.flag("confirm"))?),
        "trash empty" => {
            args(rest, "trash empty [--older-than <days>] --confirm", 0, 0)?;
            let days = match values.text("older-than") {
                None => None,
                Some(_) => Some(whole(values, "older-than", 0, 0)?),
            };
            json(trash::empty(&cx, days, values.flag("confirm"))?)
        }
        "config show" => {
            args(rest, "config show", 0, 0)?;
            json(settings::config_show(&cx))
        }
        "config set" => {
            let a = args(rest, "config set <NAME> <value>|-", 2, 2)?;
            let value = if a[1] == "-" { read_stdin()? } else { a[1].clone() };
            json(settings::config_set(&cx, &a[0], &value)?)
        }
        "config unset" => json(settings::config_unset(&cx, &args(rest, "config unset <NAME>", 1, 1)?[0])?),
        "config check" => {
            args(rest, "config check", 0, 0)?;
            json(settings::config_check(&cx))
        }
        "assistant providers" => {
            let a = args(rest, "assistant providers [<provider>] [--configured]", 0, 1)?;
            json(settings::assistant_providers(&cx, a.first().map(String::as_str), values.flag("configured"))?)
        }
        "assistant use" => {
            let a = args(rest, "assistant use <provider> <model>", 2, 2)?;
            json(settings::assistant_use(&cx, &a[0], &a[1])?)
        }
        "assistant tools" => {
            args(rest, "assistant tools", 0, 0)?;
            json(settings::assistant_tools(&cx)?)
        }
        "assistant disable" => json(settings::assistant_switch(&cx, args(rest, "assistant disable <tool>…", 1, usize::MAX)?, false)?),
        "assistant enable" => json(settings::assistant_switch(&cx, args(rest, "assistant enable <tool>…", 1, usize::MAX)?, true)?),
        "assistant test" => {
            if !rest.is_empty() && rest.len() != 2 {
                return Err(Error::usage(format!("Usage: {} assistant test [<provider> <model>]", brand::EXECUTABLE)));
            }
            json(settings::assistant_test(&cx, rest.first().map(String::as_str), rest.get(1).map(String::as_str))?)
        }
        "assistant ask" => {
            let a = args(rest, "assistant ask <node> <text>|- [--new]", 2, 2)?;
            let text = if a[1] == "-" { read_stdin()? } else { a[1].clone() };
            json(settings::assistant_ask(&cx, &a[0], &text, values.flag("new"))?)
        }
        "assistant conversations" => {
            args(rest, "assistant conversations", 0, 0)?;
            json(settings::assistant_conversations(&cx)?)
        }
        "assistant conversation" => {
            let a = args(rest, "assistant conversation <node> [--id <n>]", 1, 1)?;
            let id = match values.text("id") {
                None => None,
                Some(_) => Some(whole(values, "id", 0, 1)?),
            };
            json(settings::assistant_conversation(&cx, &a[0], id)?)
        }
        "assistant history" => json(settings::assistant_history(&cx, &args(rest, "assistant history <node>", 1, 1)?[0])?),
        "assistant move" => {
            let a = args(rest, "assistant move <node> <to-node>", 2, 2)?;
            json(settings::assistant_move(&cx, &a[0], &a[1])?)
        }
        "assistant forget" => {
            let a = args(rest, "assistant forget <node> <id> --confirm", 2, 2)?;
            if !values.flag("confirm") {
                return Err(Error::usage("deleting a conversation needs --confirm"));
            }
            let id = number(&a[1]);
            if !(id.is_finite() && id.fract() == 0.0 && id >= 1.0) {
                return Err(Error::usage(format!("\"{}\" is not a conversation id (see: {} assistant history <node>)", a[1], brand::EXECUTABLE)));
            }
            json(settings::assistant_forget(&cx, &a[0], id as u64)?)
        }
        "node claude" => json(settings::node_claude(&cx, &args(rest, "node claude <node> [--dry-run]", 1, 1)?[0], values.flag("dry-run"))?),
        "skill list" => {
            args(rest, "skill list", 0, 0)?;
            json(settings::skill_list(&cx)?)
        }
        "skill show" => {
            let a = args(rest, "skill show <name> [<file>]", 1, 2)?;
            json(settings::skill_show(&cx, &a[0], a.get(1).map(String::as_str))?)
        }
        "skill add" => {
            let a = args(rest, "skill add <folder> [--name <name>]", 1, 1)?;
            json(settings::skill_add(&cx, &resolve(&a[0])?, values.text("name"))?)
        }
        "skill remove" => json(settings::skill_remove(&cx, &args(rest, "skill remove <name>", 1, 1)?[0])?),
        "prompt list" => {
            let (at, _) = prompt_level(rest, values, "prompt list (<node> | --app)", 0)?;
            json(settings::prompt_list(&cx, at)?)
        }
        "prompt add" => {
            let (at, a) = prompt_level(rest, values, "prompt add (<node> | --app) <name> <title> <text | -> [--show <where>]", 3)?;
            let show = values.text("show").map(settings::prompt_places).transpose()?;
            let text = if a[2] == "-" { read_stdin()? } else { a[2].clone() };
            json(settings::prompt_add(&cx, at, &a[0], &a[1], &text, show.as_deref())?)
        }
        "prompt update" => {
            let (at, a) = prompt_level(rest, values, "prompt update (<node> | --app) <name> [--name <new name>] [--title <title>] [--body <text | ->] [--show <where>]", 1)?;
            let show = values.text("show").map(settings::prompt_places).transpose()?;
            let body = match values.text("body") {
                Some("-") => Some(read_stdin()?),
                other => other.map(str::to_string),
            };
            let changes = settings::PromptChanges { name: values.text("name"), title: values.text("title"), text: body.as_deref(), show: show.as_deref() };
            json(settings::prompt_update(&cx, at, &a[0], &changes)?)
        }
        "prompt remove" => {
            let (at, a) = prompt_level(rest, values, "prompt remove (<node> | --app) <name>", 1)?;
            json(settings::prompt_remove(&cx, at, &a[0])?)
        }
        "prompt off" => {
            let (at, a) = prompt_level(rest, values, "prompt off (<node> | --app) <name>", 1)?;
            json(settings::prompt_switch(&cx, at, &a[0], false)?)
        }
        "prompt on" => {
            let (at, a) = prompt_level(rest, values, "prompt on (<node> | --app) <name>", 1)?;
            json(settings::prompt_switch(&cx, at, &a[0], true)?)
        }
        "meeting available" => {
            args(rest, "meeting available [--since <yyyy-MM-dd>] [--unlinked] [--match <text>]", 0, 0)?;
            json(meetings::available(&cx, values.text("since"), values.flag("unlinked"), values.text("match"))?)
        }
        "meeting link" => {
            let a = args(rest, "meeting link <node> <meeting> [--note <text>] [--move]", 2, 2)?;
            json(meetings::link(&cx, &a[0], &a[1], values.text("note"), values.flag("move"))?)
        }
        "meeting move" => {
            let a = args(rest, "meeting move <node> <meeting> [--back]", 2, 2)?;
            json(meetings::move_(&cx, &a[0], &a[1], values.flag("back"))?)
        }
        "meeting transcript" => {
            let a = args(rest, "meeting transcript <node> <meeting>", 2, 2)?;
            json(meetings::transcript(&cx, &a[0], &a[1])?)
        }
        "meeting open" => {
            let a = args(rest, "meeting open <node> <meeting>", 2, 2)?;
            json(meetings::open_(&cx, &a[0], &a[1])?)
        }
        "meeting unlink" => {
            let a = args(rest, "meeting unlink <node> <meeting>", 2, 2)?;
            json(meetings::unlink(&cx, &a[0], &a[1])?)
        }
        "meeting list" => json(meetings::list(&cx, &args(rest, "meeting list <node> [--recursive]", 1, 1)?[0], values.flag("recursive"))?),
        "meeting where" => json(meetings::where_(&cx, &args(rest, "meeting where <meeting>", 1, 1)?[0])?),
        "search" => {
            let a = args(rest, "search <text> [--in <node>] [--transcripts]", 1, 1)?;
            json(meetings::search(&cx, &a[0], values.text("in"), values.flag("transcripts"))?)
        }
        "check" => {
            args(rest, "check", 0, 0)?;
            json(meetings::check(&cx)?)
        }
        "deck build" => {
            let a = args(rest, "deck build <node> <name.html> <file>|- --theme nbg|biks2013|aihub|instrument [--overwrite]", 3, 3)?;
            let html = || {
                if a[2] == "-" {
                    return read_stdin();
                }
                if !std::path::Path::new(&a[2]).exists() {
                    return Err(Error::not_found(format!("There is no file {}.", a[2])));
                }
                Ok(String::from_utf8_lossy(&std::fs::read(&a[2])?).into_owned())
            };
            json(decks::deck_build(&cx, &a[0], &a[1], html, values.text("theme"), values.flag("overwrite"))?)
        }
        "deck export" => {
            let a = args(rest, "deck export <node> <name.html> --to pdf|pptx [--overwrite]", 2, 2)?;
            json(decks::deck_export(&cx, &a[0], &a[1], values.text("to"), values.flag("overwrite"))?)
        }
        "deck shots" => {
            let a = args(rest, "deck shots <node> <name.html> [--slides <n,n,…>] [--save | --work <task>] [--overwrite]", 2, 2)?;
            json(decks::deck_shots(&cx, &a[0], &a[1], values.text("slides"), values.flag("save"), values.text("work"), values.flag("overwrite"))?)
        }
        "workstream detect" => {
            let a = args(rest, "workstream detect <node>", 1, 1)?;
            json(workstreams::detect(&cx, &a[0])?)
        }
        "workstream pages" => {
            let a = args(rest, "workstream pages <node> <version> [--pages <n,n-m,…>]", 2, 2)?;
            json(workstreams::pages(&cx, &a[0], &a[1], values.text("pages"))?)
        }
        "workstream pictures" => {
            let a = args(rest, "workstream pictures <node> <version> --pages <n,n-m,…>", 2, 2)?;
            json(workstreams::pictures(&cx, &a[0], &a[1], values.text("pages"))?)
        }
        "workstream save" => {
            let a = args(rest, "workstream save <node> <file>|-", 2, 2)?;
            json(workstreams::save(&cx, &a[0], || given_json(&a[1], "workstream save"))?)
        }
        "workstream clear" => {
            let a = args(rest, "workstream clear <node>", 1, 1)?;
            json(workstreams::clear(&cx, &a[0])?)
        }
        "workstream hide" => {
            let a = args(rest, "workstream hide <node> <id>...", 2, 5000)?;
            json(workstreams::hide(&cx, &a[0], &a[1..], true)?)
        }
        "workstream unhide" => {
            let a = args(rest, "workstream unhide <node> <id>...", 2, 5000)?;
            json(workstreams::hide(&cx, &a[0], &a[1..], false)?)
        }
        "workstream page" => {
            let a = args(rest, "workstream page <node>", 1, 1)?;
            json(workstreams::page(&cx, &a[0])?)
        }
        "story sources" => {
            let a = args(rest, "story sources <node> [--from <day>] [--to <day>] [--text]", 1, 1)?;
            json(workstreams::story_sources(&cx, &a[0], values.text("from"), values.text("to"), values.flag("text"))?)
        }
        "story save" => {
            let a = args(rest, "story save <node> <file>|-", 2, 2)?;
            json(workstreams::story_save(&cx, &a[0], || given_json(&a[1], "story save"))?)
        }
        "story show" => {
            let a = args(rest, "story show <node> [--language en|el]", 1, 1)?;
            json(workstreams::story_show(&cx, &a[0], values.text("language"))?)
        }
        "story clear" => {
            let a = args(rest, "story clear <node>", 1, 1)?;
            json(workstreams::story_clear(&cx, &a[0])?)
        }
        "story page" => {
            let a = args(rest, "story page <node>", 1, 1)?;
            json(workstreams::story_page(&cx, &a[0])?)
        }
        "story export" => {
            let a = args(rest, "story export <node> --to <file> [--language en|el] [--overwrite]", 1, 1)?;
            json(workstreams::story_export(&cx, &a[0], values.text("to"), values.text("language"), values.flag("overwrite"))?)
        }
        "web search" => {
            let a = args(rest, "web search <text> [--top <n>] [--topic general|news|finance] [--since day|week|month|year] [--site <domain>]...", 1, 1)?;
            let sites = values.list("site");
            json(web::search(&cx, &a[0], &web::SearchOptions { top: values.text("top").map(number), topic: values.text("topic"), since: values.text("since"), sites: &sites })?)
        }
        "web read" => json(web::read(&cx, &args(rest, "web read <url>", 1, 1)?[0])?),
        "commands" => {
            args(rest, "commands", 0, 0)?;
            Ok(Reply::Json(serde_json::from_str(include_str!("commands.json")).map_err(|e| Error::internal(e.to_string()))?))
        }
        _ => Err(Error::not_ported(name)),
    }
}

/// The commands that answer here; the others of the table answer `not-ported`.
#[cfg(test)]
pub const PORTED: &[&str] = &[
    "commands", "init", "tree", "scan", "adopt", "refresh", "top add", "top remove", "top list", "node add", "node show", "node set", "node rename", "node move",
    "node remove", "node release", "node hide", "node unhide", "node archive", "node unarchive", "node order", "note add", "note show", "ref add", "ref remove",
    "ref list", "trash list", "trash restore", "trash delete", "trash empty", "file list", "file mark", "file hide", "file unhide", "annotate", "file add", "file mkdir",
    "file move", "attachment copy", "file rename", "file remove", "work write", "work list", "work clear", "file zip", "file unzip", "file show", "email search", "email checked", "email inbox", "email folders", "mailbox mkdir", "mailbox move", "mailbox rename", "email gather", "email collect", "email peek", "email add", "email list", "email show", "email disclaimers", "email clean", "email folder list", "email folder add", "email folder rename", "email folder remove", "email move", "email hide", "email unhide", "email remove", "attachment move", "attachment mark", "attachment remove", "attachment review", "attachment archive", "attachment unarchive", "attachment keep", "attachment list", "doc mail", "mail draft", "mail list", "mail show", "mail update", "mail open", "mail send", "doc write", "doc add", "doc list", "doc show",
    "doc folder list", "doc folder add", "doc folder rename", "doc folder remove", "doc move", "doc version list", "doc version link",
    "doc version unlink", "doc make", "doc new", "doc version changes", "file render", "file pictures", "doc archive", "doc unarchive", "doc rename", "doc remove",
    "config show", "config set", "config unset", "config check", "assistant providers", "assistant use", "assistant tools", "assistant disable", "assistant enable",
    "assistant test", "assistant ask", "assistant conversations", "assistant conversation", "assistant history", "assistant move", "assistant forget", "node claude",
    "skill list", "skill show", "skill add", "skill remove", "prompt list", "prompt add", "prompt update", "prompt remove", "prompt off", "prompt on",
    "meeting available", "meeting link", "meeting move", "meeting transcript", "meeting open", "meeting unlink", "meeting list", "meeting where", "search", "check",
    "web search", "web read",
    "workstream detect", "workstream pages", "workstream pictures", "workstream save", "workstream clear", "workstream hide", "workstream unhide", "workstream page",
    "story sources", "story save", "story show", "story clear", "story page", "story export",
    "deck build", "deck export", "deck shots",
];

#[cfg(test)]
mod tests {
    use super::*;
    use crate::args::CommandTable;

    #[test]
    fn every_ported_command_is_in_the_table() {
        let table = CommandTable::load();
        for name in PORTED {
            assert!(table.command(name).is_some(), "{name} is not a command of the table");
        }
    }

    #[test]
    fn a_command_that_is_not_ported_says_so() {
        let home = std::env::temp_dir().join(format!("worktrail-commands-{}", std::process::id()));
        let at = home.to_string_lossy().into_owned();
        let config = Config::new(worktrail_core::config::ConfigInputs { home_dir: at.clone(), cwd: at, ..Default::default() }).unwrap();
        let table = CommandTable::load();
        for command in &table.commands {
            if PORTED.contains(&command.name.as_str()) {
                continue;
            }
            let error = run(&command.name, &[], &Values::default(), &config).err().expect("not ported");
            assert_eq!(error.kind, "not-ported", "{}", command.name);
        }
        std::fs::remove_dir_all(home).unwrap();
    }
}
