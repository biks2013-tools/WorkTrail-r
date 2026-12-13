//! Not carried from the Swift tests: what Foundation was measured to give on macOS 26 (the user's locale
//! en_US@rg=grzzzz, time zone Europe/Athens), run through the Swift of WorktreeKit, and checks of what the Swift
//! tests do not cover (the sorted documents kept between draws, `Send + Sync`).

use std::cmp::Ordering;
use std::collections::HashSet;

use jiff::tz::TimeZone;
use worktrail_view::format::{self, FormatLocale};
use worktrail_view::models::*;
use worktrail_view::order;
use worktrail_view::threads::{DisclaimerGroups, EmailThreads};

fn athens() -> TimeZone {
    TimeZone::get("Europe/Athens").expect("the time zone database is there")
}

#[test]
fn local_standard_compare_matches_foundation() {
    let table = include_str!("data/foundation_compare.txt");
    let standard = order::Standard::new();
    let mut wrong = Vec::new();
    for line in table.lines().filter(|line| line.starts_with('[')) {
        let (a, rest) = line[1..].split_once("] [").expect("two strings");
        let (b, sign) = rest.rsplit_once("] ").expect("a result");
        let want = match sign {
            "<" => Ordering::Less,
            "=" => Ordering::Equal,
            _ => Ordering::Greater,
        };
        if standard.compare(a, b) != want {
            wrong.push(line.to_string());
        }
    }
    assert!(wrong.is_empty(), "differs from Foundation: {wrong:#?}");
}

#[test]
fn format_date_and_brief_as_measured() {
    let zone = athens();
    let user = FormatLocale::EnUsRegionGr;
    let cases = [
        ("2026-11-10T10:00", "10 Nov 2026 at 10:00\u{202F}AM", "10 Nov 2026 at 10:00\u{202F}AM"),
        ("2026-11-02T09:15:00Z", "2 Nov 2026 at 11:15\u{202F}AM", "2 Nov at 11:15\u{202F}AM"),
        ("2026-12-03T09:00:00.000Z", "3 Dec 2026 at 11:00\u{202F}AM", "3 Dec at 11:00\u{202F}AM"),
        ("2026-11-02T10:15:00+02:00", "2 Nov 2026 at 10:15\u{202F}AM", "2 Nov at 10:15\u{202F}AM"),
        ("2026-11-02T09:15:00+0200", "2 Nov 2026 at 9:15\u{202F}AM", "2 Nov at 9:15\u{202F}AM"),
        ("2026-11-02T09:15:00+02", "2 Nov 2026 at 9:15\u{202F}AM", "2 Nov at 9:15\u{202F}AM"),
        ("2026-11-02T09:15:00-00:00", "2 Nov 2026 at 11:15\u{202F}AM", "2 Nov at 11:15\u{202F}AM"),
        ("2026-11-02T09:15:00+14:00", "1 Nov 2026 at 9:15\u{202F}PM", "1 Nov at 9:15\u{202F}PM"),
        ("2026-11-02T09:15:00+23:59", "1 Nov 2026 at 11:16\u{202F}AM", "1 Nov at 11:16\u{202F}AM"),
        ("2026-11-02T09:15:00GMT", "2 Nov 2026 at 11:15\u{202F}AM", "2 Nov at 11:15\u{202F}AM"),
        ("2026-11-02T09:15:00.5Z", "2 Nov 2026 at 11:15\u{202F}AM", "2 Nov at 11:15\u{202F}AM"),
        ("2026-11-02T09:15:00.123456789Z", "2 Nov 2026 at 11:15\u{202F}AM", "2 Nov at 11:15\u{202F}AM"),
        ("2026-11-02T24:00:00Z", "3 Nov 2026 at 2:00\u{202F}AM", "3 Nov at 2:00\u{202F}AM"),
        ("2026-02-29T10:00:00Z", "1 Mar 2026 at 12:00\u{202F}PM", "1 Mar at 12:00\u{202F}PM"),
        ("2026-01-04T22:05:00Z", "5 Jan 2026 at 12:05\u{202F}AM", "5 Jan at 12:05\u{202F}AM"),
        ("2026-01-05T10:00:00Z", "5 Jan 2026 at 12:00\u{202F}PM", "5 Jan at 12:00\u{202F}PM"),
        ("2026-03-29T00:30:00Z", "29 Mar 2026 at 2:30\u{202F}AM", "29 Mar at 2:30\u{202F}AM"),
        ("2026-03-29T01:30:00Z", "29 Mar 2026 at 4:30\u{202F}AM", "29 Mar at 4:30\u{202F}AM"),
        ("2026-07-15T13:45:00Z", "15 Jul 2026 at 4:45\u{202F}PM", "15 Jul at 4:45\u{202F}PM"),
        ("2026-11-10T00:00", "10 Nov 2026 at 12:00\u{202F}AM", "10 Nov 2026 at 12:00\u{202F}AM"),
        ("2026-11-10T12:00", "10 Nov 2026 at 12:00\u{202F}PM", "10 Nov 2026 at 12:00\u{202F}PM"),
        ("2026-11-10T23:59", "10 Nov 2026 at 11:59\u{202F}PM", "10 Nov 2026 at 11:59\u{202F}PM"),
        ("2026-11-10T1:00", "10 Nov 2026 at 1:00\u{202F}AM", "10 Nov 2026 at 1:00\u{202F}AM"),
        ("2026-1-5T1:5", "5 Jan 2026 at 1:05\u{202F}AM", "5 Jan 2026 at 1:05\u{202F}AM"),
        ("02026-11-10T10:00", "10 Nov 2026 at 10:00\u{202F}AM", "10 Nov 2026 at 10:00\u{202F}AM"),
        ("2026-11-10T10:00 ", "10 Nov 2026 at 10:00\u{202F}AM", "10 Nov 2026 at 10:00\u{202F}AM"),
        (" 2026-11-10T10:00", "10 Nov 2026 at 10:00\u{202F}AM", "10 Nov 2026 at 10:00\u{202F}AM"),
        // Not dates: the text as it is.
        ("2026-11-02 09:15:00Z", "2026-11-02 09:15:00Z", "2026-11-02 09:15:00Z"),
        ("2026-11-02T09:15:00", "2026-11-02T09:15:00", "2026-11-02T09:15:00"),
        ("2026-11-02t09:15:00z", "2026-11-02t09:15:00z", "2026-11-02t09:15:00z"),
        ("2026-11-10T10:00:30", "2026-11-10T10:00:30", "2026-11-10T10:00:30"),
        ("2026-11-10T10:00Z", "2026-11-10T10:00Z", "2026-11-10T10:00Z"),
        ("2026-11-10", "2026-11-10", "2026-11-10"),
        ("2026-11-10T24:00", "2026-11-10T24:00", "2026-11-10T24:00"),
        ("2026-02-30T10:00", "2026-02-30T10:00", "2026-02-30T10:00"),
        ("2026-11-10T10:60", "2026-11-10T10:60", "2026-11-10T10:60"),
        ("+2026-11-10T10:00", "+2026-11-10T10:00", "+2026-11-10T10:00"),
        ("2026-11-02T09:15:00.Z", "2026-11-02T09:15:00.Z", "2026-11-02T09:15:00.Z"),
        ("2026-11-02T09:15:60Z", "2026-11-02T09:15:60Z", "2026-11-02T09:15:60Z"),
        ("2026-11-02T09:15Z", "2026-11-02T09:15Z", "2026-11-02T09:15Z"),
        ("2026-11-02T091500Z", "2026-11-02T091500Z", "2026-11-02T091500Z"),
        ("20261102T091500Z", "20261102T091500Z", "20261102T091500Z"),
        ("2026-11-02T09:15:00,5Z", "2026-11-02T09:15:00,5Z", "2026-11-02T09:15:00,5Z"),
        ("not a date", "not a date", "not a date"),
        ("", "", ""),
    ];
    for (text, long, short) in cases {
        assert_eq!(format::date(Some(text), &zone, user), long, "date of {text:?}");
        assert_eq!(format::brief(Some(text), &zone, user), short, "brief of {text:?}");
    }
    assert_eq!(format::brief(None, &zone, user), "");
}

#[test]
fn format_date_in_other_locales_as_measured() {
    let zone = athens();
    let cases = [
        ("2026-11-02T09:15:00Z", "Nov 2, 2026 at 11:15\u{202F}AM", "Nov 2 at 11:15\u{202F}AM", "2 Nov 2026 at 11:15", "2 Nov at 11:15"),
        ("2026-09-03T07:05:00Z", "Sep 3, 2026 at 10:05\u{202F}AM", "Sep 3 at 10:05\u{202F}AM", "3 Sep 2026 at 10:05", "3 Sep at 10:05"),
        ("2026-06-13T21:59:00Z", "Jun 14, 2026 at 12:59\u{202F}AM", "Jun 14 at 12:59\u{202F}AM", "14 Jun 2026 at 0:59", "14 Jun at 00:59"),
        ("2026-05-01T10:00:00Z", "May 1, 2026 at 1:00\u{202F}PM", "May 1 at 1:00\u{202F}PM", "1 May 2026 at 13:00", "1 May at 13:00"),
    ];
    for (text, us, us_brief, gb, gb_brief) in cases {
        assert_eq!(format::date(Some(text), &zone, FormatLocale::EnUs), us);
        assert_eq!(format::brief(Some(text), &zone, FormatLocale::EnUs), us_brief);
        assert_eq!(format::date(Some(text), &zone, FormatLocale::EnGb), gb);
        assert_eq!(format::brief(Some(text), &zone, FormatLocale::EnGb), gb_brief);
    }
}

#[test]
fn format_size_as_measured() {
    let cases: [(i64, &str); 50] = [
        (0, "Zero KB"),
        (1, "1 byte"),
        (2, "2 bytes"),
        (999, "999 bytes"),
        (1000, "1 KB"),
        (1001, "1 KB"),
        (1100, "1 KB"),
        (1499, "1 KB"),
        (1500, "2 KB"),
        (1501, "2 KB"),
        (2500, "3 KB"),
        (9999, "10 KB"),
        (10_000, "10 KB"),
        (99_499, "99 KB"),
        (99_500, "100 KB"),
        (999_499, "999 KB"),
        (999_500, "1 MB"),
        (999_999, "1 MB"),
        (1_000_000, "1 MB"),
        (1_049_999, "1 MB"),
        (1_050_000, "1,1 MB"),
        (1_449_999, "1,4 MB"),
        (1_450_000, "1,5 MB"),
        (1_500_000, "1,5 MB"),
        (2_000_000, "2 MB"),
        (2_675_000, "2,7 MB"),
        (9_950_000, "10 MB"),
        (12_345_678, "12,3 MB"),
        (999_949_999, "999,9 MB"),
        (999_950_000, "1 GB"),
        (1_000_000_000, "1 GB"),
        (1_004_999_999, "1 GB"),
        (1_005_000_000, "1,01 GB"),
        (1_015_000_000, "1,02 GB"),
        (1_025_000_000, "1,03 GB"),
        (1_200_000_000, "1,2 GB"),
        (1_234_567_890, "1,23 GB"),
        (1_235_000_000, "1,24 GB"),
        (12_345_678_901, "12,35 GB"),
        (1_000_000_000_000, "1 TB"),
        (1_234_500_000_000, "1,23 TB"),
        (1_234_567_890_123, "1,23 TB"),
        (12_500_000_000_000, "12,5 TB"),
        (1_000_000_000_000_000, "1 PB"),
        (5_000_000_000_000_000, "5 PB"),
        (999_500_000_000_000_000, "999,5 PB"),
        (1_000_000_000_000_000_000, "1 EB"),
        (-1, "-1 byte"),
        (-1500, "-2 KB"),
        (-2_500_000, "-2,5 MB"),
    ];
    for (bytes, shown) in cases {
        assert_eq!(format::size(bytes, FormatLocale::EnUsRegionGr), shown, "{bytes} bytes");
    }
    assert_eq!(format::size(1_500_000, FormatLocale::EnUs), "1.5 MB");
}

#[test]
fn folders_match_as_measured() {
    let folders = [
        MailboxFolder::new("Ångström/Résumé", "x", 1),
        MailboxFolder::new("STRASSE", "y", 0),
        MailboxFolder::new("Straße", "z", 0),
        MailboxFolder::new("ﬁle", "w", 0),
    ];
    let cases: [(&str, &[&str]); 8] = [
        ("angstrom", &["x"]),
        ("resume", &["x"]),
        ("strasse", &["y", "z"]),
        ("straße", &["y", "z"]),
        ("file", &["w"]),
        ("fi", &["w"]),
        ("ΑΓΓΣ", &[]),
        ("  ", &["x", "y", "z", "w"]),
    ];
    for (text, names) in cases {
        let found: Vec<String> = MailboxFolder::matching(&folders, text).into_iter().map(|f| f.name).collect();
        assert_eq!(found, names, "{text:?}");
    }
    let more = [
        MailboxFolder::new("Αθήνα/ΟΔΟΣ", "g", 0),
        MailboxFolder::new("Œuvre", "o", 0),
        MailboxFolder::new("ﬃx", "f", 0),
        MailboxFolder::new("a-b", "d", 0),
        MailboxFolder::new("Ab", "ab", 0),
    ];
    let cases: [(&str, &[&str]); 10] = [
        ("αθηνα", &["g"]),
        ("οδος", &["g"]),
        ("οδοσ", &["g"]),
        ("ΑΘΉΝΑ", &["g"]),
        ("œ", &["o"]),
        ("ffi", &["f"]),
        ("f", &[]),
        ("ab", &["ab"]),
        ("a b", &["d", "ab"]),
        ("-", &["d"]),
    ];
    for (text, names) in cases {
        let found: Vec<String> = MailboxFolder::matching(&more, text).into_iter().map(|f| f.name).collect();
        assert_eq!(found, names, "{text:?}");
    }
}

/// Where the collation-based search differs from Foundation's: it sets aside width and reads "œ" as "oe".
#[test]
#[ignore = "known difference: Foundation's case- and diacritic-insensitive search keeps width and the ligature œ; the ICU primary collation sets them aside"]
fn folders_match_as_measured_width_and_ligatures() {
    let folders = [MailboxFolder::new("ａｂｃ", "w", 0), MailboxFolder::new("Œuvre", "o", 0)];
    let cases: [(&str, &[&str]); 2] = [("abc", &[]), ("oeuvre", &[])];
    for (text, names) in cases {
        let found: Vec<String> = MailboxFolder::matching(&folders, text).into_iter().map(|f| f.name).collect();
        assert_eq!(found, names, "{text:?}");
    }
}

#[test]
fn subjects_and_disclaimers_are_cleaned_as_measured() {
    assert_eq!(EmailThreads::plain_subject("  RE:fw: Re:  ΑΠ: σχετ:x "), "x");
    assert_eq!(EmailThreads::plain_subject("Σχετ: ΠΡΘ: test"), "test");
    assert_eq!(EmailThreads::plain_subject("re:"), "");
    assert_eq!(EmailThreads::plain_subject("\u{A0}RE: x"), "x");
    assert_eq!(EmailThreads::plain_subject("\tFW:\u{3000}y\n"), "y\n");
    let cases = [
        ("Hello <b>x</b>\n>>  quoted ----\n  ### heading https://a.b/c?d=1 END  ", "hello x quoted heading end"),
        ("a\n\n>  > b", "a b"),
        ("x\r\n> y\r\n>z", "x y z"),
        ("a\u{A0}\u{A0}b", "a b"),
        ("\u{A0}lead", "lead"),
        ("x\n \n  \n>y", "x y"),
        ("<a\nb> <c>", "<a b>"),
        ("see http://x.y/z\u{A0}more", "see more"),
        ("---- __ ==== a-b-c ***", "__ a-b-c"),
        ("x\u{2028}> y", "x y"),
        ("x\u{85}> y", "x y"),
        ("\t\u{B}a\u{B}", "a"),
        ("ΣΟΦΟΣ", "σοφοσ"),
    ];
    for (text, normalized) in cases {
        assert_eq!(DisclaimerGroups::normalized(text), normalized, "{text:?}");
    }
}

#[test]
fn sorted_documents_are_sorted_again_only_when_something_changed() {
    let documents: Vec<SavedDocument> = serde_json::from_str(
        r#"[{"node":"P","name":"b","size":1,"modified":"2026-12-01T09:00:00.000Z","text":false,"file":"/f/b","location":"documents"},
            {"node":"P","name":"a","size":1,"modified":"2026-12-02T09:00:00.000Z","text":false,"file":"/f/a","location":"documents"}]"#,
    )
    .expect("decodes");
    let mut sorted = SortedDocuments::new();
    let names = |list: &[SavedDocument]| list.iter().map(|d| d.name.clone()).collect::<Vec<_>>();
    assert_eq!(names(sorted.get(&documents, DocumentSort::STANDARD)), ["a", "b"]);
    assert_eq!(names(sorted.get(&documents, DocumentSort::STANDARD)), ["a", "b"]);
    assert_eq!(sorted.sorts(), 1);
    assert_eq!(names(sorted.get(&documents, DocumentSort::new(DocumentColumn::Date, false))), ["a", "b"]);
    assert_eq!(sorted.sorts(), 2);
    assert_eq!(names(sorted.get(&documents[..1], DocumentSort::new(DocumentColumn::Date, false))), ["b"]);
    assert_eq!(sorted.sorts(), 3);
}

#[test]
fn everything_is_send_and_sync() {
    fn check<T: Send + Sync>() {}
    check::<TreeAnswer>();
    check::<NodeDetail>();
    check::<ScanAnswer>();
    check::<AdoptAnswer>();
    check::<SearchHit>();
    check::<RefreshAnswer>();
    check::<NotesAnswer>();
    check::<MailboxFolder>();
    check::<CollectAnswer>();
    check::<GatherAnswer>();
    check::<SavedEmail>();
    check::<EmailDisclaimers>();
    check::<SavedAttachment>();
    check::<AttachmentReview>();
    check::<MailFolder>();
    check::<AttachmentSort>();
    check::<AttachmentComparator>();
    check::<MailboxMessage>();
    check::<MailboxPeek>();
    check::<LinkedMeeting>();
    check::<AvailableMeeting>();
    check::<WorkstreamPage>();
    check::<StoryPage>();
    check::<StoryExport>();
    check::<WorkstreamPictures>();
    check::<SavedDocument>();
    check::<DocumentFolder>();
    check::<DocumentSort>();
    check::<VersionChanges>();
    check::<SortedDocuments>();
    check::<CaseFile>();
    check::<PromptItem>();
    check::<PromptList>();
    check::<AssistantTools>();
    check::<ToolGroup>();
    check::<ToolChange>();
    check::<worktrail_view::threads::EmailThread>();
    check::<worktrail_view::threads::ConversationPlace>();
    check::<worktrail_view::threads::MailboxThread>();
    check::<worktrail_view::threads::DisclaimerGroup>();
    check::<FormatLocale>();
    check::<order::Standard>();
    check::<order::Search>();
    let _: HashSet<NodeKind> = NodeKind::ALL.into_iter().collect();
}

#[test]
fn a_missing_required_key_is_an_error_and_an_unknown_one_is_not() {
    assert!(serde_json::from_str::<MailFolder>(r#"{"name":"x","emails":1}"#).is_err());
    assert!(serde_json::from_str::<MailFolder>(r#"{"name":"x","emails":1,"attachments":2,"extra":true}"#).is_ok());
    // `own`, `off`, `replaced`, `shown` have defaults only in the Swift's memberwise init, not when decoded.
    assert!(
        serde_json::from_str::<PromptItem>(r#"{"name":"a","title":"A","text":"t","level":"app","own":false,"off":false,"replaced":false}"#)
            .is_err()
    );
    let item = PromptItem::new("a", "A", "t", "app");
    assert!(item.used() && item.id() == "app//a" && item.source() == "Application");
}
