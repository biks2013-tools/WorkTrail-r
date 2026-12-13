//! The rules of the tree that upstream states in its Rules section, checked in the core, through the operations.

use jiff::Timestamp;
use std::sync::atomic::{AtomicU8, Ordering};
use worktrail_core::config::{Config, ConfigInputs, Flags};
use worktrail_core::ops::{Context, tree};
use worktrail_core::ports::{Clock, Ids};

struct FixedClock;

impl Clock for FixedClock {
    fn now(&self) -> Timestamp {
        "2026-12-12T10:00:00.123Z".parse().unwrap()
    }

    fn local(&self, at: Timestamp) -> jiff::ZonedDateTime {
        at.to_zoned_datetime(jiff::tz::TimeZone::UTC)
    }
}

struct CountingIds(AtomicU8);

impl Ids for CountingIds {
    fn random(&self) -> [u8; 8] {
        [self.0.fetch_add(1, Ordering::SeqCst); 8]
    }
}

struct Scratch {
    base: std::path::PathBuf,
    config: Config,
}

impl Scratch {
    fn new(name: &str) -> Scratch {
        let base = std::env::temp_dir().join(format!("worktrail-rules-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(base.join("home")).unwrap();
        let base = base.canonicalize().unwrap();
        let text = |p: std::path::PathBuf| p.to_string_lossy().into_owned();
        let config = Config::new(ConfigInputs {
            env: Vec::new(),
            home_dir: text(base.join("home")),
            cwd: text(base.join("home")),
            flags: Flags { root: Some(text(base.join("root"))), ..Default::default() },
        })
        .unwrap();
        Scratch { base, config }
    }

    fn root(&self) -> std::path::PathBuf {
        self.base.join("root")
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.base);
    }
}

/// Every file under a folder, with its content.
fn files(dir: &std::path::Path) -> Vec<(String, Vec<u8>)> {
    let mut out = Vec::new();
    for entry in std::fs::read_dir(dir).unwrap() {
        let entry = entry.unwrap();
        if entry.file_type().unwrap().is_dir() {
            out.extend(files(&entry.path()));
        } else {
            out.push((entry.file_name().to_string_lossy().into_owned(), std::fs::read(entry.path()).unwrap()));
        }
    }
    out.sort();
    out
}

#[test]
fn ids_and_times_come_from_the_ports() {
    let s = Scratch::new("ports");
    let ids = CountingIds(AtomicU8::new(0));
    let cx = Context { config: &s.config, clock: &FixedClock, ids: &ids, mail: &worktrail_core::ports::NoMail, svg: &worktrail_core::ports::NoMachine, renderer: &worktrail_core::ports::NoMachine, pdf: &worktrail_core::ports::NoMachine, programs: &worktrail_core::ports::NoPrograms, program: None, web: &worktrail_core::web_port::NoWeb };
    tree::init(&cx).unwrap();
    let a = tree::node_add(&cx, "/", "A", "topic", None, &[]).unwrap();
    assert_eq!(a.id, "aaaaaaaa");
    let b = tree::node_add(&cx, "/", "B", "topic", None, &[]).unwrap();
    assert_eq!(b.id, "bbbbbbbb");
    let written = std::fs::read_to_string(s.root().join("A/node.json")).unwrap();
    assert!(written.contains("\"created\": \"2026-12-12T10:00:00.123Z\""), "{written}");
    assert_eq!(tree::note_add(&cx, "A", "x").unwrap().added, "2026-12-12 10:00");
}

#[test]
fn removing_a_node_needs_a_yes_and_erases_nothing() {
    let s = Scratch::new("remove");
    let cx = Context::system(&s.config);
    tree::init(&cx).unwrap();
    tree::node_add(&cx, "/", "Case", "project", None, &[]).unwrap();
    tree::node_add(&cx, "Case", "Part", "topic", None, &[]).unwrap();
    std::fs::write(s.root().join("Case/Part/paper.txt"), "the user's own file").unwrap();
    let before = files(&s.root().join("Case"));

    let refused = tree::node_remove(&cx, "Case", false).unwrap_err();
    assert_eq!(refused.kind, "usage");
    assert!(refused.message.contains("Repeat with --confirm"), "{}", refused.message);
    assert_eq!(files(&s.root().join("Case")), before, "nothing moves without the yes");

    let removed = tree::node_remove(&cx, "Case", true).unwrap();
    assert_eq!(removed.removed, ["Case", "Case/Part"]);
    assert!(!s.root().join("Case").exists());
    assert!(removed.moved_to.starts_with(&s.root().join(".trash").to_string_lossy().into_owned()));
    assert_eq!(files(std::path::Path::new(&removed.moved_to)), before, "everything is in the trash as it was");
    let index = std::fs::read_to_string(s.root().join(".trash/.index.json")).unwrap();
    assert!(index.contains(&format!("\"from\": \"{}\"", s.root().join("Case").to_string_lossy())), "{index}");
}

#[test]
fn releasing_a_node_keeps_its_folder_and_adopting_brings_the_same_node_back() {
    let s = Scratch::new("release");
    let cx = Context::system(&s.config);
    tree::init(&cx).unwrap();
    let made = tree::node_add(&cx, "/", "Case", "project", Some("active"), &["t".to_string()]).unwrap();
    std::fs::write(s.root().join("Case/paper.txt"), "kept").unwrap();
    tree::node_release(&cx, "Case").unwrap();
    assert!(s.root().join("Case/node.released.json").exists());
    assert!(!s.root().join("Case/node.json").exists());
    assert_eq!(std::fs::read_to_string(s.root().join("Case/paper.txt")).unwrap(), "kept");
    assert_eq!(tree::tree(&cx, None, u64::MAX).unwrap().children.len(), 0);

    let back = tree::adopt(&cx, vec![("Case".to_string(), "topic")]).unwrap();
    assert_eq!(back.adopted[0].id, made.id);
    assert!(back.adopted[0].restored);
    let shown = tree::node_show(&cx, "Case").unwrap();
    assert_eq!((shown.summary.kind.as_str(), shown.summary.status.as_deref(), shown.summary.tags.as_slice()), ("topic", Some("active"), &["t".to_string()][..]));
    assert!(!s.root().join("Case/node.released.json").exists());
}

#[test]
fn a_project_collection_outside_the_root_is_never_moved_or_trashed() {
    let s = Scratch::new("outside");
    let cx = Context::system(&s.config);
    let outside = s.base.join("Outside");
    std::fs::create_dir_all(&outside).unwrap();
    tree::top_add(&cx, &[outside.to_string_lossy().into_owned()], "project").unwrap();
    tree::node_add(&cx, "/", "Inside", "folder", None, &[]).unwrap();
    assert_eq!(tree::node_move(&cx, "Outside", "Inside").unwrap_err().kind, "conflict");
    assert_eq!(tree::node_remove(&cx, "Outside", true).unwrap_err().kind, "usage");
    assert_eq!(tree::node_release(&cx, "Outside").unwrap_err().kind, "usage");
    assert!(outside.join("node.json").exists());
    // What is removed inside it goes to its own trash, not across to the root's.
    // Its path is the node's place in the tree, not the folder's path from the root (upstream: Worktree BUG-042).
    assert_eq!(tree::node_add(&cx, "Outside", "Part", "topic", None, &[]).unwrap().path, "Outside/Part");
    let removed = tree::node_remove(&cx, "Outside/Part", true).unwrap();
    assert!(removed.moved_to.starts_with(&outside.join(".trash").to_string_lossy().into_owned()), "{}", removed.moved_to);
    // Taking it out of the tree leaves the folder and its node.json.
    tree::top_remove(&cx, "Outside").unwrap();
    assert!(outside.join("node.json").exists());
}

#[test]
fn refresh_only_writes_node_files() {
    let s = Scratch::new("refresh");
    let cx = Context::system(&s.config);
    tree::init(&cx).unwrap();
    tree::node_add(&cx, "/", "Case", "project", None, &[]).unwrap();
    std::fs::create_dir_all(s.root().join("Case/plain/deeper")).unwrap();
    std::fs::write(s.root().join("Case/plain/a.txt"), "a").unwrap();
    let dirs = |root: &std::path::Path| {
        let mut out = Vec::new();
        let mut todo = vec![root.to_path_buf()];
        while let Some(dir) = todo.pop() {
            for entry in std::fs::read_dir(&dir).unwrap() {
                let entry = entry.unwrap();
                if entry.file_type().unwrap().is_dir() {
                    todo.push(entry.path());
                }
                out.push(entry.path());
            }
        }
        out.sort();
        out
    };
    let before = dirs(&s.root());
    let result = tree::refresh(&cx, None, false).unwrap();
    assert_eq!(result.result.plain.len(), 1, "a new folder is listed, not made a node");
    assert_eq!(dirs(&s.root()), before, "no folder or file appears, moves or goes");
    assert!(!s.root().join("Case/plain/node.json").exists());
}

#[test]
fn keys_this_program_does_not_know_survive_a_change() {
    let s = Scratch::new("unknown");
    let cx = Context::system(&s.config);
    tree::init(&cx).unwrap();
    tree::node_add(&cx, "/", "Case", "project", None, &[]).unwrap();
    let file = s.root().join("Case/node.json");
    std::fs::write(&file, "{\n  \"later\": {\"z\": 1, \"a\": 2},\n  \"id\": \"abcdefgh\",\n  \"kind\": \"project\",\n  \"title\": \"Case\",\n  \"tags\": [],\n  \"refs\": []\n}\n").unwrap();
    tree::node_hide(&cx, "Case").unwrap();
    let written = std::fs::read_to_string(&file).unwrap();
    let keys: Vec<&str> = written.lines().filter(|l| l.starts_with("  \"")).map(|l| l.trim().split('"').nth(1).unwrap()).collect();
    assert_eq!(keys, ["later", "id", "kind", "title", "tags", "refs", "hidden", "updated"]);
    assert!(written.contains("\"z\": 1,\n    \"a\": 2"), "{written}");
    assert!(written.ends_with("}\n"));
}

#[test]
fn the_trash_is_erased_only_with_a_yes_and_only_the_trash() {
    use worktrail_core::ops::trash;
    let s = Scratch::new("erase");
    let cx = Context::system(&s.config);
    tree::init(&cx).unwrap();
    tree::node_add(&cx, "/", "Case", "project", None, &[]).unwrap();
    tree::node_add(&cx, "/", "Stays", "project", None, &[]).unwrap();
    std::fs::write(s.root().join("Case/paper.txt"), "12345").unwrap();
    tree::node_remove(&cx, "Case", true).unwrap();
    let listed = trash::list(&cx).unwrap();
    assert_eq!((listed.len(), listed[0].name.as_str(), listed[0].folder), (1, "Case", true));

    let refused = trash::empty(&cx, None, false).unwrap_err();
    assert_eq!(refused.kind, "usage");
    assert!(refused.message.contains("Repeat with --confirm"), "{}", refused.message);
    assert_eq!(trash::delete(&cx, &[listed[0].id.clone()], false).unwrap_err().kind, "usage");
    assert_eq!(trash::list(&cx).unwrap().len(), 1, "nothing goes without the yes");
    // A path outside a trash names nothing that can be erased.
    let outside = s.root().join("Stays").to_string_lossy().into_owned();
    assert_eq!(trash::delete(&cx, &[outside], true).unwrap_err().kind, "not-found");

    let back = trash::restore(&cx, &listed[0].id, None).unwrap();
    assert_eq!(back.to, s.root().join("Case").to_string_lossy());
    assert_eq!(std::fs::read_to_string(s.root().join("Case/paper.txt")).unwrap(), "12345");
    tree::node_remove(&cx, "Case", true).unwrap();
    let erased = trash::empty(&cx, None, true).unwrap();
    assert_eq!(erased.items, 1);
    assert!(trash::list(&cx).unwrap().is_empty());
    assert!(s.root().join("Stays/node.json").exists());
}

#[test]
fn files_are_removed_only_with_a_yes_and_never_replaced() {
    use worktrail_core::ops::{documents, files};
    let s = Scratch::new("files");
    let cx = Context::system(&s.config);
    tree::init(&cx).unwrap();
    tree::node_add(&cx, "/", "Case", "project", None, &[]).unwrap();
    let case = s.root().join("Case");
    std::fs::create_dir_all(case.join("Papers")).unwrap();
    std::fs::write(case.join("Papers/offer.pdf"), "the user's").unwrap();
    let one = |text: &str| vec![text.to_string()];

    // Removing: nothing moves without the yes; with it, the file is in the trash as it was.
    assert_eq!(files::file_remove(&cx, "Case", &one("Papers/offer.pdf"), false).unwrap_err().kind, "usage");
    assert!(case.join("Papers/offer.pdf").exists());
    files::file_mark(&cx, "Case", &one("Papers/offer.pdf"), Some("document")).unwrap();
    let removed = files::file_remove(&cx, "Case", &one("Papers/offer.pdf"), true).unwrap();
    assert_eq!(std::fs::read_to_string(&removed.removed[0].moved_to).unwrap(), "the user's");
    assert!(!std::fs::read_to_string(case.join("node.json")).unwrap().contains("\"files\""), "the mark of a file that is gone is dropped");

    // Bringing in: a taken name is refused and the file that is there stays as it was; the source is not changed.
    let outside = s.base.join("offer.pdf");
    std::fs::write(&outside, "from outside").unwrap();
    std::fs::write(case.join("offer.pdf"), "already here").unwrap();
    let source = one(&outside.to_string_lossy());
    assert_eq!(files::file_add(&cx, "Case", &source, None, false).unwrap_err().kind, "conflict");
    assert_eq!(std::fs::read_to_string(case.join("offer.pdf")).unwrap(), "already here");
    let added = files::file_add(&cx, "Case", &source, None, true).unwrap();
    assert_eq!(added.added[0].name, "offer 2.pdf");
    assert_eq!(std::fs::read_to_string(case.join("offer.pdf")).unwrap(), "already here");
    assert_eq!(std::fs::read_to_string(&outside).unwrap(), "from outside");

    // Moving: never onto something that is there, never out of the node.
    std::fs::write(case.join("Papers/offer.pdf"), "another").unwrap();
    assert_eq!(files::file_move(&cx, "Case", &one("offer.pdf"), Some("Papers")).unwrap_err().kind, "conflict");
    assert_eq!(files::file_move(&cx, "Case", &one("offer.pdf"), Some("../Elsewhere")).unwrap_err().kind, "not-found");
    assert_eq!(std::fs::read_to_string(case.join("Papers/offer.pdf")).unwrap(), "another");

    // Packing and unpacking: the archive is never written over a file, and unpacking replaces nothing.
    let zipped = files::file_zip(&cx, "Case", &one("Papers"), Some("papers")).unwrap();
    assert_eq!((zipped.file.as_str(), zipped.entries.as_slice()), ("papers.zip", &["Papers/offer.pdf".to_string()][..]));
    assert_eq!(files::file_zip(&cx, "Case", &one("Papers"), Some("papers.zip")).unwrap_err().kind, "conflict");
    let unpacked = files::file_unzip(&cx, "Case", "papers.zip", Some("Unpacked")).unwrap();
    assert_eq!(unpacked.files, ["Unpacked/Papers/offer.pdf"]);
    assert_eq!(std::fs::read_to_string(case.join("Unpacked/Papers/offer.pdf")).unwrap(), "another");
    std::fs::write(case.join("Unpacked/Papers/offer.pdf"), "changed since").unwrap();
    assert_eq!(files::file_unzip(&cx, "Case", "papers.zip", Some("Unpacked")).unwrap_err().kind, "conflict");
    assert_eq!(std::fs::read_to_string(case.join("Unpacked/Papers/offer.pdf")).unwrap(), "changed since");

    // Documents: a file of the node shown as a document is never written over, and removing needs the yes.
    files::file_mark(&cx, "Case", &one("Papers"), Some("document")).unwrap();
    let text = || Ok("new text".to_string());
    let over = documents::doc_write(&cx, "Case", "Papers/offer.pdf", documents::TextSource::Text(&text), true, None);
    assert!(over.is_err());
    assert_eq!(std::fs::read_to_string(case.join("Papers/offer.pdf")).unwrap(), "another");
    assert_eq!(documents::doc_remove(&cx, "Case", &one("offer.pdf"), false).unwrap_err().kind, "usage");
    assert!(case.join("Papers/offer.pdf").exists());
}

#[test]
fn an_archive_cannot_write_outside_its_folder() {
    use worktrail_core::ops::files;
    use worktrail_office::zip::{ZipFile, write_zip};
    let s = Scratch::new("zipslip");
    let cx = Context::system(&s.config);
    tree::init(&cx).unwrap();
    tree::node_add(&cx, "/", "Case", "project", None, &[]).unwrap();
    let case = s.root().join("Case");
    let zip = write_zip(&[
        ZipFile { name: "../escaped.txt", data: b"x", modified: None },
        ZipFile { name: "/absolute.txt", data: b"x", modified: None },
        ZipFile { name: "ok/../../also.txt", data: b"x", modified: None },
        ZipFile { name: "node.json", data: b"{}", modified: None },
        ZipFile { name: "_emails/x.txt", data: b"x", modified: None },
        ZipFile { name: "__MACOSX/._good.txt", data: b"x", modified: None },
        ZipFile { name: "inner\\good.txt", data: b"fine", modified: None },
    ]);
    std::fs::write(case.join("bad.zip"), zip).unwrap();
    let unpacked = files::file_unzip(&cx, "Case", "bad.zip", None).unwrap();
    assert_eq!(unpacked.files, ["bad/inner/good.txt"]);
    assert_eq!(unpacked.skipped.len(), 5);
    assert!(!s.root().join("escaped.txt").exists() && !case.join("escaped.txt").exists() && !s.root().join("also.txt").exists());
    assert!(std::fs::read_to_string(case.join("node.json")).unwrap().contains("\"id\""), "the node's own file is as it was");
    assert!(!case.join("bad/node.json").exists() && !case.join("bad/_emails").exists());
}

#[test]
fn text_is_shown_in_parts_counted_as_upstream_counts() {
    use worktrail_core::ops::files;
    let s = Scratch::new("show");
    let cx = Context::system(&s.config);
    tree::init(&cx).unwrap();
    tree::node_add(&cx, "/", "Case", "project", None, &[]).unwrap();
    std::fs::write(s.root().join("Case/notes.md"), "ab😀cd").unwrap();
    // The face is two units: the whole is 6, and a part that ends inside it carries U+FFFD for the half.
    let whole = files::file_show(&cx, "Case", "notes.md", 0, None).unwrap();
    assert_eq!((whole.characters, whole.text.as_str(), whole.next, whole.kind.as_str()), (6, "ab😀cd", None, "text"));
    let part = files::file_show(&cx, "Case", "notes.md", 1, Some(2)).unwrap();
    assert_eq!((part.text.as_str(), part.next), ("b\u{fffd}", Some(3)));
    let rest = files::file_show(&cx, "Case", "notes.md", 4, Some(10)).unwrap();
    assert_eq!((rest.text.as_str(), rest.next), ("cd", None));
}
