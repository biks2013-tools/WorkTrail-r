//! The rules of the mail commands that do not depend on the mail command itself: what the core may ask of the
//! mailbox, and when. A stand-in port records every call and answers from a small mailbox.
//!
//! - Nothing in the mailbox is deleted or marked, by any command.
//! - A message moves only by `email gather --confirm`; a folder moves or is renamed only with `confirm`.
//! - `drafts send` is asked only by `mail send`, with `confirm`, the hash of what was shown, for a draft made
//!   from that node.
//! - A file is attached only from the node.
//! - A refusal asks the mailbox nothing that changes it.

use serde_json::{Value, json};
use std::path::PathBuf;
use std::sync::Mutex;
use worktrail_core::config::{Config, ConfigInputs, Flags};
use worktrail_core::ops::mail::{DraftOptions, Inbox};
use worktrail_core::ops::{Context, files, mail, tree};
use worktrail_core::ports::{Mail, MailFailure, MailRun};

/// A mailbox of two messages and a few folders, as m365mail would answer about it.
#[derive(Default)]
struct Mailbox {
    calls: Mutex<Vec<String>>,
    /// The draft, when one is made: its JSON.
    draft: Mutex<Option<Value>>,
    /// `messages get` fails this many times before it answers.
    down: Mutex<u32>,
    pauses: Mutex<Vec<u64>>,
}

impl Mailbox {
    fn calls(&self) -> Vec<String> {
        self.calls.lock().unwrap().clone()
    }

    /// The calls that change the mailbox: everything but reading and opening a window.
    fn changes(&self) -> Vec<String> {
        let reads = ["folders list", "messages get", "messages list", "messages search", "messages thread", "attachments download", "drafts get", "open "];
        self.calls().into_iter().filter(|call| !reads.iter().any(|read| call.starts_with(read))).collect()
    }

    fn forget(&self) {
        self.calls.lock().unwrap().clear();
    }
}

fn message(id: &str, folder: &str) -> Value {
    json!({ "id": id, "conversationId": "c1", "subject": "The offer", "sent": "2026-11-02T09:15:00Z", "received": "2026-11-02T09:15:05Z", "folderId": folder,
        "from": { "name": "Anna", "address": "anna@example.com" }, "to": [], "cc": [], "body": "Text.", "attachments": [{ "id": "a1", "name": "offer.pdf", "size": 5 }] })
}

impl Mail for Mailbox {
    fn run(&self, command: &str, args: &[String], input: Option<&str>, _cancellable: bool) -> Result<MailRun, MailFailure> {
        assert_eq!(command, "the-mail-command");
        self.calls.lock().unwrap().push(args.join(" "));
        let ok = |value: Value| Ok(MailRun { code: Some(0), stdout: value.to_string(), stderr: String::new() });
        let fail = |message: &str| Ok(MailRun { code: Some(1), stdout: String::new(), stderr: json!({ "error": { "message": message } }).to_string() });
        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        match args.as_slice() {
            ["folders", "list"] => ok(json!([
                { "id": "f-inbox", "name": "Inbox", "path": "Inbox", "wellKnownName": "inbox", "parentId": "root" },
                { "id": "f-x", "name": "Project X", "path": "Inbox/Project X", "parentId": "f-inbox" },
                { "id": "f-arch", "name": "Archive", "path": "Archive", "parentId": "root" },
                { "id": "f-bin", "name": "Deleted Items", "path": "Deleted Items", "wellKnownName": "deleteditems", "parentId": "root" },
                { "id": "f-old", "name": "Old", "path": "Deleted Items/Old", "parentId": "f-bin" },
            ])),
            ["messages", "get", id, ..] => {
                let mut down = self.down.lock().unwrap();
                if *down > 0 {
                    *down -= 1;
                    return fail("Microsoft Graph error 429: throttled");
                }
                if *id == "m1" { ok(message("m1", "f-inbox")) } else { fail(&format!("No message {id}")) }
            }
            ["messages", "list", ..] => ok(json!({ "messages": [] })),
            ["messages", "search", ..] => ok(json!({ "count": 0 })),
            ["messages", "move", ids @ .., "--to", to] => ok(json!({ "succeeded": ids, "failed": [], "newIds": { "m1": format!("m1@{to}") } })),
            ["attachments", "download", _, "--out", out, ..] => {
                std::fs::create_dir_all(out).unwrap();
                let path = format!("{out}/offer.pdf");
                std::fs::write(&path, "xxxxx").unwrap();
                ok(json!([{ "id": "a1", "path": path, "size": 5 }]))
            }
            ["folders", "create", name, ..] => ok(json!({ "id": format!("f-new-{name}"), "name": name })),
            ["folders", "move", ..] | ["folders", "rename", ..] => ok(json!({})),
            ["drafts", "new", ..] => {
                let draft = json!({ "id": "d1", "subject": "Hello", "to": [{ "name": "a", "address": "a@example.com" }], "cc": [], "bcc": [], "attachments": [], "authored": input.unwrap_or(""), "body": input.unwrap_or("") });
                *self.draft.lock().unwrap() = Some(draft.clone());
                ok(draft)
            }
            ["drafts", "get", "d1", "--full"] => match self.draft.lock().unwrap().clone() {
                Some(draft) => ok(draft),
                None => fail("No draft d1"),
            },
            ["drafts", "update", "d1", ..] => {
                let mut draft = self.draft.lock().unwrap();
                draft.as_mut().unwrap()["authored"] = json!(input.unwrap_or(""));
                ok(draft.clone().unwrap())
            }
            ["drafts", "send", "d1", "--confirm"] => ok(json!({ "sent": "d1" })),
            ["open", ..] => Ok(MailRun { code: Some(0), ..MailRun::default() }),
            other => panic!("the mailbox was asked something this test does not know: {other:?}"),
        }
    }

    fn pause(&self, milliseconds: u64) {
        self.pauses.lock().unwrap().push(milliseconds);
    }
}

struct Scratch {
    base: PathBuf,
    config: Config,
}

impl Scratch {
    fn new(name: &str) -> Scratch {
        let base = std::env::temp_dir().join(format!("worktrail-mail-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(base.join("home")).unwrap();
        std::fs::create_dir_all(base.join("cwd")).unwrap();
        let base = base.canonicalize().unwrap();
        let text = |sub: &str| base.join(sub).to_string_lossy().into_owned();
        let config = Config::new(ConfigInputs {
            env: Vec::new(),
            home_dir: text("home"),
            cwd: text("cwd"),
            flags: Flags { root: Some(text("root")), meetings_dir: None, mail_command: Some("the-mail-command".to_string()) },
        })
        .unwrap();
        Scratch { base, config }
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.base);
    }
}

fn one(text: &str) -> Vec<String> {
    vec![text.to_string()]
}

fn quiet(_: &str, _: usize, _: usize) {}

#[test]
fn the_mailbox_changes_only_where_the_user_said_so() {
    let s = Scratch::new("changes");
    let mailbox = Mailbox::default();
    let cx = Context::system(&s.config).with_mail(&mailbox);
    tree::init(&cx).unwrap();
    tree::node_add(&cx, "/", "Case", "project", None, &[]).unwrap();

    // Reading and saving: the mailbox is only read.
    mail::email_search(&cx, "offer", None, None, None).unwrap();
    mail::email_peek(&cx, "m1").unwrap();
    mail::email_folders(&cx, None).unwrap();
    let added = mail::email_add(&cx, "Case", "m1", false, true, &[], None).unwrap();
    let key = added["emails"][0]["key"].as_str().unwrap().to_string();
    mail::email_list(&cx, "Case", false, true).unwrap();
    mail::email_show(&cx, "Case", &key).unwrap();
    mail::email_hide(&cx, "Case", &one(&key), true).unwrap();
    mail::attachment_list(&cx, "Case", false).unwrap();
    mail::attachment_review(&cx, "Case", false).unwrap();
    mail::email_inbox(&cx, "Case", Inbox::Set("inbox/project x"), true).unwrap();
    assert_eq!(mailbox.changes(), Vec::<String>::new());

    // Gathering: listed without the yes, moved only with it.
    let listed = mail::email_gather(&cx, "Case", false, None, &mut quiet).unwrap();
    assert_eq!(listed["toMove"].as_array().unwrap().len(), 1);
    assert_eq!(mailbox.changes(), Vec::<String>::new());
    let moved = mail::email_gather(&cx, "Case", true, None, &mut quiet).unwrap();
    assert_eq!(moved["moved"].as_array().unwrap().len(), 1);
    assert_eq!(mailbox.changes(), ["messages move m1 --to f-x"]);
    assert_eq!(mail::email_show(&cx, "Case", &key).unwrap()["messageId"], "m1@f-x", "the id the message has now is kept");
    mailbox.forget();

    // Collecting only reads, with the yes too.
    mail::email_collect(&cx, "Case", true, true, &mut quiet).unwrap();
    assert_eq!(mailbox.changes(), Vec::<String>::new());

    // Folders: a plan without the yes; refusals ask nothing; nothing goes into or out of Deleted Items.
    let plan = mail::mailbox_move(&cx, "Inbox/Project X", Some("Archive"), false).unwrap();
    assert_eq!((plan["moved"].clone(), plan["nodes"][0]["becomes"].clone()), (json!(false), json!("Archive/Project X")));
    assert_eq!(mail::mailbox_rename(&cx, "Inbox/Project X", "Y", false).unwrap()["renamed"], false);
    for refused in [
        mail::mailbox_move(&cx, "Inbox", Some("Archive"), true),
        mail::mailbox_move(&cx, "Inbox/Project X", Some("Deleted Items"), true),
        mail::mailbox_move(&cx, "Deleted Items/Old", None, true),
        mail::mailbox_move(&cx, "Inbox/Project X", Some("Inbox/Project X"), true),
        mail::mailbox_rename(&cx, "Inbox", "Mine", true),
        mail::mailbox_rename(&cx, "Deleted Items/Old", "New", true),
        mail::mailbox_rename(&cx, "Inbox/Project X", "a/b", true),
        mail::mailbox_mkdir(&cx, "Deleted Items/Old/More"),
        mail::mailbox_mkdir(&cx, "Nowhere/More"),
    ] {
        assert!(matches!(refused.unwrap_err().kind.as_str(), "usage" | "not-found"));
    }
    assert_eq!(mailbox.changes(), Vec::<String>::new());
    assert_eq!(mail::mailbox_mkdir(&cx, "Archive/New").unwrap()["created"], json!(["Archive/New"]));
    assert_eq!(mail::mailbox_move(&cx, "Inbox/Project X", Some("Archive"), true).unwrap()["moved"], true);
    assert_eq!(mailbox.changes(), ["folders create New --parent f-arch", "folders move f-x --to f-arch"]);
    assert_eq!(mail::email_inbox(&cx, "Case", Inbox::Show, false).unwrap()["mailboxFolder"], "Archive/Project X", "the node follows its folder");

    // Whatever was asked in all of this, nothing deletes and nothing marks.
    for call in mailbox.calls() {
        let verb = call.split(' ').take(2).collect::<Vec<_>>().join(" ");
        assert!(!["delete", "remove", "mark", "flag", "read", "junk", "archive", "send"].iter().any(|word| verb.contains(word)), "the mailbox was asked: {call}");
    }
}

#[test]
fn an_email_goes_out_only_by_send_with_the_yes_and_the_hash() {
    let s = Scratch::new("send");
    let mailbox = Mailbox::default();
    let cx = Context::system(&s.config).with_mail(&mailbox);
    tree::init(&cx).unwrap();
    tree::node_add(&cx, "/", "Case", "project", None, &[]).unwrap();
    tree::node_add(&cx, "/", "Other", "project", None, &[]).unwrap();
    std::fs::write(s.base.join("root/Case/notes.txt"), "of the node").unwrap();
    std::fs::write(s.base.join("outside.txt"), "not of the node").unwrap();
    let options = |attach: Vec<String>| move || Ok(DraftOptions { to: one("a@example.com"), subject: Some("Hello".to_string()), text: Some("The text.".to_string()), attach: attach.clone(), ..DraftOptions::default() });

    // A file is attached only from the node: a path from elsewhere makes no draft at all.
    let outside = s.base.join("outside.txt").to_string_lossy().into_owned();
    for path in [outside.as_str(), "../Other/node.json", "/etc/hosts"] {
        assert_eq!(mail::mail_draft(&cx, "Case", &[], &options(one(path)), false).unwrap_err().kind, "not-found");
    }
    assert_eq!(mailbox.calls(), Vec::<String>::new());

    let made = mail::mail_draft(&cx, "Case", &[], &options(one("notes.txt")), false).unwrap();
    assert!(mailbox.calls()[0].starts_with("drafts new --to a@example.com --subject Hello --attach "));
    assert!(mailbox.calls()[0].ends_with("/root/Case/notes.txt --body-file -"));
    let hash = made["hash"].as_str().unwrap().to_string();
    mailbox.forget();

    // Not without the yes, not without the hash, not with another hash, not from another node.
    assert_eq!(mail::mail_send(&cx, "Case", "d1", Some(&hash), false).unwrap_err().kind, "usage");
    assert_eq!(mail::mail_send(&cx, "Case", "d1", None, true).unwrap_err().kind, "usage");
    assert_eq!(mail::mail_send(&cx, "Case", "d1", Some("0000000000000000"), true).unwrap_err().kind, "conflict");
    assert_eq!(mail::mail_send(&cx, "Other", "d1", Some(&hash), true).unwrap_err().kind, "not-found");
    assert_eq!(mail::mail_send(&cx, "Case", "d2", Some(&hash), true).unwrap_err().kind, "not-found");
    // The draft changed since it was shown: the hash that was approved no longer sends it.
    mail::mail_update(&cx, "Case", "d1", &|| Ok(DraftOptions { text: Some("Another text.".to_string()), ..DraftOptions::default() }), &[]).unwrap();
    assert_eq!(mail::mail_send(&cx, "Case", "d1", Some(&hash), true).unwrap_err().kind, "conflict");
    assert!(!mailbox.calls().iter().any(|call| call.starts_with("drafts send")), "{:?}", mailbox.calls());

    let shown = mail::mail_show(&cx, "Case", "d1").unwrap();
    let sent = mail::mail_send(&cx, "Case", "d1", shown["hash"].as_str(), true).unwrap();
    assert_eq!(sent["sent"], true);
    assert_eq!(mailbox.calls().iter().filter(|call| call.starts_with("drafts send")).count(), 1);
    // Sent once: it is no draft any more.
    assert_eq!(mail::mail_send(&cx, "Case", "d1", shown["hash"].as_str(), true).unwrap_err().kind, "conflict");
    assert_eq!(mailbox.calls().iter().filter(|call| call.starts_with("drafts send")).count(), 1);

    // `doc mail` makes a draft and never sends.
    mailbox.forget();
    worktrail_core::ops::documents::doc_write(&cx, "Case", "memo.md", worktrail_core::ops::documents::TextSource::Text(&|| Ok("a memo".to_string())), false, None).unwrap();
    mail::doc_mail(&cx, "Case", &one("memo.md"), &one("z@example.com"), None, true).unwrap();
    assert_eq!(mailbox.changes().len(), 1);
    assert!(mailbox.changes()[0].starts_with("drafts new --subject memo --to z@example.com --attach "));
    let _ = files::file_list(&cx, "Case", false).unwrap();
}

#[test]
fn a_call_that_fails_is_tried_again_and_a_missing_message_is_not() {
    let s = Scratch::new("retry");
    let mailbox = Mailbox::default();
    let cx = Context::system(&s.config).with_mail(&mailbox);
    tree::init(&cx).unwrap();
    tree::node_add(&cx, "/", "Case", "project", None, &[]).unwrap();
    mail::email_add(&cx, "Case", "m1", false, false, &[], None).unwrap();
    mail::email_inbox(&cx, "Case", Inbox::Set("Archive"), false).unwrap();
    // The mailbox is busy three times, then answers: the fourth try is the last.
    *mailbox.down.lock().unwrap() = 3;
    let listed = mail::email_gather(&cx, "Case", false, None, &mut quiet).unwrap();
    assert_eq!(listed["toMove"].as_array().unwrap().len(), 1);
    assert_eq!(*mailbox.pauses.lock().unwrap(), [1000, 2000, 4000]);
    *mailbox.down.lock().unwrap() = 4;
    let failed = mail::email_gather(&cx, "Case", false, None, &mut quiet).unwrap_err();
    assert!(failed.kind == "mail" && failed.message.contains("429"), "{failed:?}");
    // Without a way to the mailbox, a mail command fails and says why; the others work.
    let bare = Context::system(&s.config);
    assert_eq!(mail::email_search(&bare, "x", None, None, None).unwrap_err().kind, "mail");
    assert_eq!(mail::email_list(&bare, "Case", false, false).unwrap().len(), 1);
}
