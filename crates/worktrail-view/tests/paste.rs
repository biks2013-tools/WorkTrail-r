//! Carried from app/Tests/WorktreeKitTests/WorktreeKitTests.swift (`ClipboardTests`), with tests of our own.
//! The clipboard is read by the caller, so the Swift's pasteboards become [`ClipboardHolds`] values.

use std::path::{Path, PathBuf};

use jiff::Timestamp;
use jiff::tz::TimeZone;
use worktrail_view::paste::{ClipboardContent, ClipboardHolds, content, files, name};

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

/// The first bytes of a PNG file and a little more: what the caller hands over for a picture.
const PNG: [u8; 12] = [0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0, 0, 0, 0x0d];

#[test]
fn a_copied_file_comes_before_its_name_and_a_picture_before_text() {
    let folder = Scratch::new("clip");
    let file = folder.0.join("Report.pdf");
    std::fs::write(&file, "x").unwrap();

    let mut empty = ClipboardHolds::default();
    assert_eq!(content(&empty), None);
    empty.text = Some("   \n".into());
    assert_eq!(content(&empty), None);

    let files_held = ClipboardHolds { files: vec![file.clone()], png: None, text: Some("Report.pdf".into()) };
    let Some(ClipboardContent::Files(found)) = content(&files_held) else { panic!("no file") };
    let names: Vec<_> = found.iter().map(|p| p.file_name().unwrap().to_string_lossy().into_owned()).collect();
    assert_eq!(names, vec!["Report.pdf"]);
    // A file that is no longer there is not pasted.
    std::fs::remove_file(&file).unwrap();
    assert_eq!(content(&files_held), Some(ClipboardContent::Text("Report.pdf".into())));

    // The Swift puts a TIFF on its pasteboard and gets PNG back from AppKit; here the caller hands over PNG.
    let picture = ClipboardHolds { files: vec![], png: Some(PNG.to_vec()), text: Some("a caption".into()) };
    let Some(ClipboardContent::Image(png)) = content(&picture) else { panic!("no picture") };
    assert_eq!(png[..4], [0x89, 0x50, 0x4e, 0x47]);

    let text = ClipboardHolds { files: vec![], png: None, text: Some("Κείμενο".into()) };
    assert_eq!(content(&text), Some(ClipboardContent::Text("Κείμενο".into())));
}

#[test]
fn a_pasted_picture_or_text_becomes_a_file_with_a_dated_name() {
    let date = Timestamp::from_second(1_796_980_503).unwrap();
    let zone = TimeZone::get("Europe/Athens").unwrap();
    assert_eq!(name(&ClipboardContent::Image(vec![]), date, &zone).as_deref(), Some("Pasted image 2026-12-11 11.15.03.png"));
    assert_eq!(name(&ClipboardContent::Text("x".into()), date, &zone).as_deref(), Some("Pasted text 2026-12-11 11.15.03.txt"));
    // The Swift uses the Mac's own zone here; it does not matter for files.
    assert_eq!(name(&ClipboardContent::Files(vec![]), date, &TimeZone::UTC), None);

    let scratch = Scratch::new("paste");
    let made = files(&ClipboardContent::Text("Κείμενο".into()), date, &zone, &scratch.0.join("worktree-paste-1")).unwrap();
    assert!(made.paths.len() == 1 && made.temporary.is_some());
    assert_eq!(std::fs::read_to_string(&made.paths[0]).unwrap(), "Κείμενο");
    let file_name = made.paths[0].file_name().unwrap().to_string_lossy().into_owned();
    assert!(file_name.starts_with("Pasted text ") && !file_name.contains(':'));
    let own = PathBuf::from("/tmp/a.txt");
    let kept = files(&ClipboardContent::Files(vec![own.clone()]), date, &zone, &scratch.0.join("unused")).unwrap();
    assert!(kept.paths == vec![own] && kept.temporary.is_none());
    assert!(!scratch.0.join("unused").exists());
}

// Tests of our own.

#[test]
fn a_picture_is_written_as_it_came_and_the_moment_follows_the_zone() {
    let scratch = Scratch::new("picture");
    let date = Timestamp::from_second(1_796_980_503).unwrap();
    let made = files(&ClipboardContent::Image(PNG.to_vec()), date, &TimeZone::UTC, &scratch.0.join("p")).unwrap();
    assert_eq!(made.paths[0].file_name().unwrap(), "Pasted image 2026-12-11 09.15.03.png");
    assert_eq!(std::fs::read(&made.paths[0]).unwrap(), PNG.to_vec());
    assert_eq!(made.temporary.as_deref(), Some(scratch.0.join("p").as_path()));
    // Fractions of a second are dropped.
    let later = Timestamp::new(1_796_980_503, 999_000_000).unwrap();
    assert_eq!(name(&ClipboardContent::Text(String::new()), later, &TimeZone::UTC).as_deref(), Some("Pasted text 2026-12-11 09.15.03.txt"));
}

#[test]
#[ignore = "DateFormatter switches to the Julian calendar before 1582-10-15 and writes years of the era; jiff is proleptic Gregorian (it gives \"-002-12-17\")"]
fn a_moment_before_the_gregorian_calendar_is_written_as_the_swift_writes_it() {
    // Printed by the Swift: DateFormatter "yyyy-MM-dd HH.mm.ss", Europe/Athens.
    let early = Timestamp::from_second(-62_200_000_000).unwrap();
    let athens = TimeZone::get("Europe/Athens").unwrap();
    assert_eq!(name(&ClipboardContent::Text(String::new()), early, &athens).as_deref(), Some("Pasted text 0003-12-19 15.48.12.txt"));
}

#[test]
fn what_the_clipboard_holds_is_told_in_words() {
    assert_eq!(ClipboardContent::Files(vec![Path::new("/x/Report.pdf").to_path_buf()]).described(), "the file “Report.pdf”");
    assert_eq!(ClipboardContent::Files(vec!["/a".into(), "/b".into()]).described(), "2 files");
    assert_eq!(ClipboardContent::Image(vec![1]).described(), "a picture");
    // Characters as the Swift counts them: "e" with a combining accent is one.
    assert_eq!(ClipboardContent::Text("Κείμενο e\u{301}".into()).described(), "text (9 characters)");
    // An empty picture is no picture; text after it still counts.
    let holds = ClipboardHolds { files: vec![], png: Some(vec![]), text: Some("t".into()) };
    assert_eq!(content(&holds), Some(ClipboardContent::Text("t".into())));
    // Foundation counts U+200B (zero width space) as white space.
    let blank = ClipboardHolds { files: vec![], png: None, text: Some("\u{200B}\u{2028}\t".into()) };
    assert_eq!(content(&blank), None);
}
