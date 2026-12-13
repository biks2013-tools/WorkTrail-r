//! Tests carried over from app/Tests/WorktreeKitTests/WorktreeKitTests.swift, with their JSON fixtures as they are
//! and their expected values unchanged. Each test is named after the Swift one.

use std::collections::{BTreeMap, HashSet};

use jiff::tz::TimeZone;
use worktrail_view::format::{self, FormatLocale};
use worktrail_view::models::*;
use worktrail_view::threads::{DisclaimerGroups, EmailThreads, MailboxThreads};

fn decode<T: serde::de::DeserializeOwned>(json: &str) -> T {
    serde_json::from_str(json).expect("the fixture decodes")
}

fn quoted(value: Option<&str>) -> String {
    value.map_or_else(|| "null".to_string(), |value| format!("\"{value}\""))
}

#[test]
fn emails_are_grouped_into_conversations() {
    let email = |key: &str, subject: &str, sent: &str, conversation: Option<&str>| {
        format!(
            r#"{{"node":"N","key":"{key}","subject":"{subject}","from":null,"to":[],"cc":[],"sent":"{sent}","conversationId":{},"webLink":null,"note":null,"folder":"/f","body":"/f/body.md","attachments":[]}}"#,
            quoted(conversation)
        )
    };
    let json = format!(
        "[{}]",
        [
            email("b", "RE: Προσφορά", "2026-11-03", Some("c1")),
            email("a", "Προσφορά", "2026-11-02", Some("c1")),
            email("z", "Άλλο", "2026-11-05", None),
            email("y", "ΑΠ: FW: Άλλο", "2026-11-06", None),
        ]
        .join(",")
    );
    let threads = EmailThreads::group(&decode::<Vec<SavedEmail>>(&json));
    assert_eq!(threads.iter().map(|t| t.subject.as_str()).collect::<Vec<_>>(), ["Άλλο", "Προσφορά"]);
    assert_eq!(
        threads.iter().map(|t| t.messages.iter().map(|m| m.key.as_str()).collect::<Vec<_>>()).collect::<Vec<_>>(),
        [vec!["z", "y"], vec!["a", "b"]]
    );
    // Shown newest first or oldest first; the conversation keeps its own order.
    let keys = |messages: Vec<SavedEmail>| messages.into_iter().map(|m| m.key).collect::<Vec<_>>();
    assert_eq!(keys(EmailThreads::shown(&threads[1].messages, true)), ["b", "a"]);
    assert_eq!(keys(EmailThreads::shown(&threads[1].messages, false)), ["a", "b"]);
    assert_eq!(threads[1].latest(), "2026-11-03");
    // Where an email stands in its conversation, for moving to the one before or after it (P-187).
    let all: Vec<SavedEmail> = decode(&json);
    let place = EmailThreads::conversation("N|b", &all).expect("found");
    assert_eq!(keys(place.messages), ["a", "b"]);
    assert_eq!(place.index, 1);
    assert_eq!(EmailThreads::conversation("N|y", &all).map(|p| p.index), Some(1));
    assert!(EmailThreads::conversation("N|nope", &all).is_none());
}

#[test]
fn mailbox_results_are_grouped_into_conversations() {
    let message = |id: &str, subject: &str, received: &str, conversation: Option<&str>| {
        format!(
            r#"{{"id":"{id}","subject":"{subject}","from":null,"received":"{received}","hasAttachments":false,"folder":"Inbox","preview":"","conversationId":{}}}"#,
            quoted(conversation)
        )
    };
    let json = format!(
        "[{}]",
        [
            message("m3", "RE: Προσφορά", "2026-11-04", Some("c1")),
            message("m9", "Άλλο", "2026-11-03", None),
            message("m1", "Προσφορά", "2026-11-02", Some("c1")),
            message("m8", "FW: Άλλο", "2026-11-01", None),
        ]
        .join(",")
    );
    let threads = MailboxThreads::group(&decode::<Vec<MailboxMessage>>(&json));
    assert_eq!(threads.iter().map(|t| t.subject.as_str()).collect::<Vec<_>>(), ["Προσφορά", "Άλλο"]);
    assert_eq!(
        threads.iter().map(|t| t.messages.iter().map(|m| m.id.as_str()).collect::<Vec<_>>()).collect::<Vec<_>>(),
        [vec!["m1", "m3"], vec!["m8", "m9"]]
    );
}

#[test]
fn decodes_a_peek() {
    let json = r#"{"id":"m1","conversationId":"c1","subject":"S","from":{"name":"A","address":"a@x"},"to":[],"cc":[],"sent":"2026-11-02T09:15:00Z","received":null,"webLink":null,"attachments":[{"name":"a.pdf","size":5,"contentType":null}],"text":"Hi","savedIn":[{"id":"n","path":"P/X","title":"X"}]}"#;
    let peek: MailboxPeek = decode(json);
    assert_eq!(peek.attachments.iter().map(|a| a.name.as_str()).collect::<Vec<_>>(), ["a.pdf"]);
    assert_eq!(peek.saved_in.iter().map(|h| h.path.as_str()).collect::<Vec<_>>(), ["P/X"]);
}

#[test]
fn decodes_disclaimers() {
    let json = r##"[{"key":"k1","subject":"S","from":{"name":"A","address":"a@x"},"sent":"2026-11-02T09:15:00Z","cleaned":null,"hash":"abc","start":7,"lines":["# S","","- From: A","- To: B","- Sent: x","","---","","Hi","","Confidential."],"parts":[{"id":"10-10","from":10,"to":10,"reasons":["confidentiality notice"],"text":"Confidential."}]}]"##;
    let found: Vec<EmailDisclaimers> = decode(json);
    assert_eq!(found[0].parts.iter().map(|p| p.id.as_str()).collect::<Vec<_>>(), ["10-10"]);
    assert_eq!(found[0].lines[found[0].parts[0].from as usize], "Confidential.");
}

#[test]
fn disclaimers_are_grouped_by_what_they_say() {
    let part = |id: &str, text: &str| {
        format!(r#"{{"id":"{id}","from":1,"to":2,"reasons":["confidentiality notice"],"text":"{text}"}}"#)
    };
    let email = |key: &str, parts: &[String]| -> EmailDisclaimers {
        decode(&format!(
            r#"{{"key":"{key}","subject":"S","from":null,"sent":null,"hash":"h","start":0,"lines":[],"parts":[{}]}}"#,
            parts.join(",")
        ))
    };
    // The Swift's "\\n" is a backslash and an n in the JSON: a new line once decoded.
    let a = email("a", &[part("1-2", "Banner"), part("5-6", r"This is confidential <https://x/1>.\n> More.")]);
    let b = email("b", &[part("7-8", r"> This is  CONFIDENTIAL <https://x/2>.\nMore.")]);
    let groups = DisclaimerGroups::group(&[("n|a".to_string(), a), ("n|b".to_string(), b)]);
    assert_eq!(groups.iter().map(|g| g.emails()).collect::<Vec<_>>(), [2, 1]);
    assert_eq!(groups[0].occurrences.iter().map(|o| o.key()).collect::<Vec<_>>(), ["n|a|5-6", "n|b|7-8"]);
    assert_eq!(groups[1].text, "Banner");
}

#[test]
fn recordings_sort_by_time_either_way() {
    let times: Vec<(usize, &str)> =
        ["2026-11-19T10:00", "2026-11-02T09:00", "2026-11-19T10:00", "2026-12-01T08:30"].into_iter().enumerate().collect();
    let offsets = |sorted: Vec<(usize, &str)>| sorted.into_iter().map(|t| t.0).collect::<Vec<_>>();
    assert_eq!(offsets(MeetingOrder::sorted(&times, false, |t| t.1.to_string())), [1, 0, 2, 3]);
    assert_eq!(offsets(MeetingOrder::sorted(&times, true, |t| t.1.to_string())), [3, 0, 2, 1]);
}

#[test]
fn story_page_is_decoded() {
    let json = r#"{"node":"P","file":"/t/stories/x/index.html","written":true,"saved":"2026-12-03T10:00:00.000Z","chapters":[{"id":"start","title":"The start","from":"2026-11-02","to":"2026-11-05"}],"coverage":{"emails":40,"cited":22,"outside":5,"after":3,"undated":0,"through":"2026-11-05"},"emails":["k1"],"files":["/f/a.pdf"],"versions":["abc123"]}"#;
    let page: StoryPage = decode(json);
    assert_eq!(page.chapters.iter().map(|c| c.id.as_str()).collect::<Vec<_>>(), ["start"]);
    assert_eq!(page.standing(), "1 chapter(s) · 22 of 40 emails cited · 3 email(s) after the last chapter");
    assert!(page.request().starts_with("Go on with the project narrative"));
    // A page written before languages is still read; with them, the request for the other language is the app's own words.
    assert!(page.original.is_none() && page.translation_request("el").is_some() && page.translation_request("fr").is_none());
    let both: StoryPage = decode(&json.replace(
        r#""written":true,"#,
        r#""written":true,"original":"en","untranslated":{"el":1},"#,
    ));
    assert_eq!(both.untranslated, Some(BTreeMap::from([("el".to_string(), 1)])));
    assert!(
        both.translation_request("el").is_some_and(|request| request.contains("into Greek"))
            && both.translation_request("en").is_none()
    );
    let none: StoryPage = decode(
        r#"{"node":"P","file":"/t/i.html","written":false,"saved":null,"chapters":[],"coverage":{"emails":40,"cited":0,"outside":0,"after":0,"undated":0,"through":null},"emails":[],"files":[],"versions":[]}"#,
    );
    assert!(none.standing().starts_with("No project narrative yet: 40 saved email(s)"));
    assert!(none.request().starts_with("Write the project narrative"));
}

#[test]
fn documents_sort_by_name_or_by_date_and_time() {
    let row = |name: &str, modified: &str, sent: Option<&str>| {
        format!(
            r#"{{"node":"P","name":"{name}","size":1,"modified":"{modified}","sent":{},"text":false,"file":"/f/{name}","location":"documents","note":null}}"#,
            quoted(sent)
        )
    };
    let json = format!(
        "[{}]",
        [
            row("doc10.pdf", "2026-12-01T09:00:00.000Z", None),
            // An attachment: saved in December, sent in the morning of 2 November, an hour before Doc2.
            row("doc1.pdf", "2026-12-03T09:00:00.000Z", Some("2026-11-02T10:15:00+02:00")),
            row("Doc2.pdf", "2026-11-02T09:15:00.000Z", None),
        ]
        .join(",")
    );
    let rows: Vec<SavedDocument> = decode(&json);
    let names = |sort: DocumentSort| sort.sorted(&rows).into_iter().map(|d| d.name).collect::<Vec<_>>();
    assert_eq!(names(DocumentSort::STANDARD), ["doc1.pdf", "Doc2.pdf", "doc10.pdf"]);
    assert_eq!(names(DocumentSort::new(DocumentColumn::Name, false)), ["doc10.pdf", "Doc2.pdf", "doc1.pdf"]);
    assert_eq!(names(DocumentSort::new(DocumentColumn::Date, true)), ["doc1.pdf", "Doc2.pdf", "doc10.pdf"]);
    assert_eq!(names(DocumentSort::new(DocumentColumn::Date, false)), ["doc10.pdf", "Doc2.pdf", "doc1.pdf"]);
    assert_eq!(rows[1].date(), "2026-11-02T10:15:00+02:00");
    assert_eq!(DocumentSort::from_text(Some("date:desc")), Some(DocumentSort::new(DocumentColumn::Date, false)));
    assert_eq!(DocumentSort::from_text(Some("size:asc")), None);
    // A list from a CLI that does not say `sent` is still read.
    let old: Vec<SavedDocument> = decode(
        r#"[{"node":"P","name":"a","size":1,"modified":"2026-12-01T09:00:00.000Z","text":false,"file":"/f/a","location":"documents","note":null}]"#,
    );
    assert_eq!(old[0].date(), old[0].modified);
    // A list from a CLI that does not say `folder` is still read: in no folder.
    assert_eq!(old[0].in_folder(), "");
}

#[test]
fn a_document_knows_its_line_of_versions() {
    let row = |name: &str, version: &str| {
        format!(
            r#"{{"node":"P","name":"{name}","size":1,"modified":"2026-12-01T09:00:00.000Z","sent":null,"text":true,"file":"/d/{name}","location":"documents","note":null,"archived":false,"folder":"","version":{version}}}"#
        )
    };
    let json = format!(
        "[{}]",
        [
            row("c.md", r#"{"number":3,"of":3,"previous":"/d/b.md","next":null}"#),
            row("a.md", r#"{"number":1,"of":3,"previous":null,"next":"/d/b.md"}"#),
            row("alone.md", "null"),
            row("b.md", r#"{"number":2,"of":3,"previous":"/d/a.md","next":"/d/c.md"}"#),
            // A line whose other documents are not in the list (they are in a node that is not shown) ends where they are missing.
            row("torn.md", r#"{"number":2,"of":3,"previous":"/gone/x.md","next":"/gone/y.md"}"#),
        ]
        .join(",")
    );
    let documents: Vec<SavedDocument> = decode(&json);
    let named = |name: &str| documents.iter().find(|d| d.name == name).expect("listed").clone();
    let names = |line: Vec<SavedDocument>| line.into_iter().map(|d| d.name).collect::<Vec<_>>();
    assert_eq!(names(named("b.md").line(&documents)), ["a.md", "b.md", "c.md"]);
    assert_eq!(names(named("c.md").line(&documents)), ["a.md", "b.md", "c.md"]);
    assert!(named("alone.md").line(&documents).is_empty());
    assert_eq!(names(named("torn.md").line(&documents)), ["torn.md"]);
    let b = named("b.md");
    assert!(b.version.as_ref().map(|v| v.number) == Some(2) && b.version.as_ref().map(|v| v.of) == Some(3));
}

#[test]
fn document_folders_are_shown_unless_one_above_is_closed() {
    let json = r#"[{"node":"P","path":"Reports","name":"Reports","documents":2,"file":"/n/_documents/Reports"},{"node":"P","path":"Contracts/2026/Q1","name":"Q1","documents":0,"file":"/q"},{"node":"P","path":"Contracts","name":"Contracts","documents":1,"file":"/c"},{"node":"P","path":"Contracts/2026","name":"2026","documents":3,"file":"/y"},{"node":"P","path":"Contracts 2","name":"Contracts 2","documents":0,"file":"/c2"}]"#;
    let folders: Vec<DocumentFolder> = decode(json);
    let paths = |shown: Vec<DocumentFolder>| shown.into_iter().map(|f| f.path).collect::<Vec<_>>();
    let closed = |names: &[&str]| names.iter().map(|n| n.to_string()).collect::<HashSet<_>>();
    assert_eq!(
        paths(DocumentFolder::visible(&folders, &closed(&[]))),
        ["Contracts", "Contracts/2026", "Contracts/2026/Q1", "Contracts 2", "Reports"]
    );
    // A closed folder still shows; what is under it does not, and a folder whose name only starts the same does.
    assert_eq!(paths(DocumentFolder::visible(&folders, &closed(&["Contracts"]))), ["Contracts", "Contracts 2", "Reports"]);
    assert_eq!(
        paths(DocumentFolder::visible(&folders, &closed(&["Contracts/2026"]))),
        ["Contracts", "Contracts/2026", "Contracts 2", "Reports"]
    );
    let deep = folders.iter().find(|f| f.path == "Contracts/2026/Q1").expect("listed");
    assert!(deep.depth() == 2 && deep.parent() == "Contracts/2026" && folders[0].parent().is_empty());
    let document: SavedDocument = decode(
        r#"{"node":"P","name":"a.md","size":1,"modified":"2026-12-01T09:00:00.000Z","sent":null,"text":true,"file":"/n/_documents/Reports/a.md","location":"documents","note":null,"archived":false,"folder":"Reports"}"#,
    );
    assert_eq!(document.in_folder(), "Reports");
}

#[test]
fn attachments_sort_by_the_chosen_column() {
    let row = |name: &str, size: i64, subject: &str, from: Option<&str>, sent: Option<&str>, node: &str| {
        let sender = from.map_or_else(|| "null".to_string(), |from| format!(r#"{{"name":"{from}","address":null}}"#));
        format!(
            r#"{{"node":"{node}","name":"{name}","size":{size},"file":"/f/{name}{size}","note":null,"email":{{"key":"k","subject":"{subject}","from":{sender},"sent":{}}}}}"#,
            quoted(sent)
        )
    };
    let json = format!(
        "[{}]",
        [
            row("doc10.pdf", 300, "b", Some("Ζωή"), Some("2026-08-01T10:00:00Z"), "P"),
            row("Doc2.pdf", 100, "A", None, None, "P/Q"),
            row("doc1.pdf", 200, "c", Some("anna"), Some("2026-07-01T10:00:00Z"), "P"),
        ]
        .join(",")
    );
    let rows: Vec<SavedAttachment> = decode(&json);
    let names = |sort: AttachmentSort| sort.sorted(&rows).into_iter().map(|a| a.name).collect::<Vec<_>>();
    use AttachmentColumn::*;
    assert_eq!(names(AttachmentSort::new(Name, true)), ["doc1.pdf", "Doc2.pdf", "doc10.pdf"]);
    assert_eq!(names(AttachmentSort::new(Name, false)), ["doc10.pdf", "Doc2.pdf", "doc1.pdf"]);
    assert_eq!(names(AttachmentSort::new(Size, false)), ["doc10.pdf", "doc1.pdf", "Doc2.pdf"]);
    assert_eq!(names(AttachmentSort::new(Email, true)), ["Doc2.pdf", "doc10.pdf", "doc1.pdf"]);
    assert_eq!(names(AttachmentSort::STANDARD), ["Doc2.pdf", "doc1.pdf", "doc10.pdf"]);
    assert_eq!(names(AttachmentSort::new(From, true)), ["Doc2.pdf", "doc1.pdf", "doc10.pdf"]);
    // What a header click gives back, and what is kept between launches.
    assert_eq!(
        AttachmentSort::from_comparator(&AttachmentSort::new(Size, false).comparator()),
        Some(AttachmentSort::new(Size, false))
    );
    assert_eq!(AttachmentSort::from_text(Some("node:desc")), Some(AttachmentSort::new(Node, false)));
    assert_eq!(AttachmentSort::from_text(Some("colour:asc")), None);
    assert_eq!(AttachmentSort::new(Email, true).text(), "email:asc");
}

#[test]
fn mail_folders_are_decoded() {
    let folders: Vec<MailFolder> = decode(r#"[{"name":"Συμβάσεις","emails":2,"attachments":3}]"#);
    assert_eq!(folders.iter().map(|f| f.id()).collect::<Vec<_>>(), ["Συμβάσεις"]);
    let json = r#"{"node":"P","name":"a.pdf","size":1,"file":"/f/a.pdf","note":null,"mailFolder":"Συμβάσεις","ownFolder":true,"email":{"key":"k","subject":"s","from":null,"sent":null}}"#;
    let row: SavedAttachment = decode(json);
    assert!(row.mail_folder.as_deref() == Some("Συμβάσεις") && row.own_folder == Some(true) && row.folder_name() == "Συμβάσεις");
    assert_eq!(
        AttachmentSort::from_text(Some("folder:desc")),
        Some(AttachmentSort::new(AttachmentColumn::Folder, false))
    );
}

#[test]
fn collect_answer_is_decoded() {
    let json = r#"{"node":"P","folder":"Inbox/P","inFolder":3,"alreadySaved":2,"partial":false,"toSave":[{"id":"m9","key":"k9","subject":"Invite","from":{"name":"A","address":"a@x"},"sent":"2026-11-02T09:15:00Z","hasAttachments":false,"meetingRequest":true}],"saved":[],"failed":[]}"#;
    let plan: CollectAnswer = decode(json);
    assert!(
        plan.to_save.iter().map(|r| r.subject.as_str()).collect::<Vec<_>>() == ["Invite"]
            && plan.to_save[0].meeting_request
            && plan.already_saved == 2
            && !plan.partial
    );
}

#[test]
fn workstream_page_is_decoded() {
    let json = r#"{"node":"Bank/Project X","file":"/tool/workstreams/abc/index.html","saved":null,"streams":3,"named":0,"versions":5,"streamIds":["auto-1","offer"],"versionIds":["aa11"],"files":["/tree/a.pdf"],"emails":["k1"]}"#;
    let page: WorkstreamPage = decode(json);
    assert_eq!(page.file, "/tool/workstreams/abc/index.html");
    assert_eq!(page.saved, None);
    assert!(page.files == ["/tree/a.pdf"] && page.emails == ["k1"]);
    assert!(page.stream_ids == ["auto-1", "offer"] && page.version_ids == ["aa11"]);
}

#[test]
fn attachment_review_is_decoded() {
    let json = r#"{"proposals":[{"node":"P","file":"/f/1/a.pdf","name":"a.pdf","size":5,"sent":"2026-11-02T09:15:00Z","email":{"key":"k1","subject":"s"},"reason":"copy","strong":true,"document":false,"replacedBy":{"file":"/f/2/a.pdf","name":"a.pdf","sent":null,"subject":"RE: s"}},{"node":"P","file":"/f/1/b_v1.pdf","name":"b_v1.pdf","size":5,"sent":null,"email":{"key":"k1","subject":"s"},"reason":"similar","strong":false,"document":true,"replacedBy":{"file":"/f/2/b_v2.pdf","name":"b_v2.pdf","sent":null,"subject":"RE: s"}}],"strong":1}"#;
    let review: AttachmentReview = decode(json);
    assert!(review.strong == 1 && review.proposals.iter().map(|p| p.id()).collect::<Vec<_>>() == ["/f/1/a.pdf", "/f/1/b_v1.pdf"]);
    assert!(review.proposals[0].replaced_by.file == "/f/2/a.pdf" && review.proposals[0].why().contains("same content"));
    assert!(review.proposals[1].why().contains("similar name") && review.proposals[1].document);
    // `archived` comes with `attachment list`; a list made before it has none.
    let row = r#"{"node":"P","name":"a.pdf","size":1,"file":"/f/a.pdf","note":null,"mailFolder":null,"ownFolder":false,"document":false,"archived":true,"email":{"key":"k","subject":"s","from":null,"sent":null}}"#;
    assert!(decode::<SavedAttachment>(row).is_archived());
}

#[test]
fn decodes_a_tree() {
    let json = r#"{"root":"/r","node":null,"children":[{"id":"a","path":"Bank","kind":"folder","title":"Bank","status":null,"tags":[],"meetings":0,"emails":0,"documents":0,"references":0,"children":[{"id":"b","path":"Bank/X","kind":"project","title":"X","status":"active","tags":["ai"],"meetings":2,"emails":1,"documents":3,"references":1,"children":[]}]}]}"#;
    let tree: TreeAnswer = decode(json);
    assert_eq!(tree.children[0].flattened().iter().map(|i| i.id.as_str()).collect::<Vec<_>>(), ["a", "b"]);
    assert_eq!(
        tree.children[0].children_or_nil().and_then(|c| c.first()).and_then(|c| c.status.as_deref()),
        Some("active")
    );
    assert!(tree.children[0].children[0].children_or_nil().is_none());
}

/// From ViewMemoryTests.swift.
#[test]
fn hidden_nodes_and_files_are_decoded() {
    let item: TreeItem = decode(
        r#"{"id":"a","path":"A","kind":"project","title":"A","status":null,"tags":[],"meetings":0,"emails":0,"documents":0,"references":0,"children":[],"folder":"/x/A","external":false,"hidden":true}"#,
    );
    assert!(item.is_hidden());
    let file: CaseFile = decode(
        r#"{"node":"A","path":"build/x.txt","name":"x.txt","type":"file","depth":1,"size":1,"modified":"2026-01-01T00:00:00.000Z","role":null,"marked":null,"hidden":true,"hiddenHere":false,"text":true,"file":"/x/A/build/x.txt"}"#,
    );
    assert!(file.is_hidden() && file.hidden_here == Some(false));
}

#[test]
fn decodes_a_search_hit() {
    let json = r#"[{"node":"Bank/X","id":"b","type":"note","where":"/r/Bank/X/notes.md","text":"hello"}]"#;
    let hits: Vec<SearchHit> = decode(json);
    assert_eq!(hits[0].node_id, "b");
    assert!(hits[0].location.ends_with("notes.md"));
}

#[test]
fn formats_dates_of_both_shapes() {
    let zone = TimeZone::get("Europe/Athens").expect("the time zone database is there");
    let date = |text: Option<&str>| format::date(text, &zone, FormatLocale::EnUsRegionGr);
    assert!(date(Some("2026-11-10T10:00")).contains("2026"));
    assert!(date(Some("2026-11-02T09:15:00Z")).contains("2026"));
    assert_eq!(date(Some("not a date")), "not a date");
    assert_eq!(date(None), "");
}

#[test]
fn the_changes_of_a_version_are_decoded_and_walked_in_order() {
    let json = r#"
        {"node":"A/B","document":{"name":"plan v2.md","file":"/x/plan v2.md","number":2,"of":2,"date":"2026-12-10T10:00:00.000Z"},
         "against":{"name":"plan v1.md","file":"/x/plan v1.md","number":1,"of":2,"date":"2026-12-09T10:00:00.000Z"},
         "compared":true,"reason":null,"unit":"section","parts":3,"same":1,"changed":1,"added":1,"noText":1,"note":null,"paged":false,"pair":null,
         "removed":[{"page":3,"title":"Risks"}],
         "pages":[{"page":1,"title":"Summary","state":"new","was":null,"empty":false},
                  {"page":2,"title":"Scope","state":"same","was":1,"empty":false},
                  {"page":3,"title":"Costs","state":"changed","was":2,"empty":false,"text":"now 15000","cut":false,"before":"was 12000",
                   "words":[{"kind":"removed","text":"was 12000"},{"kind":"added","text":"now 15000"}]},
                  {"page":4,"title":"","state":"new","was":null,"empty":true}]}
        "#;
    let changes: VersionChanges = decode(json);
    assert_eq!(changes.against.as_ref().and_then(|a| a.number), Some(1));
    assert_eq!(changes.steps(), [Step::Part(1), Step::Part(3), Step::Gone(3)]);
    assert_eq!(
        changes.pages[2].words.as_ref().map(|w| w.iter().map(|r| r.kind.as_str()).collect::<Vec<_>>()),
        Some(vec!["removed", "added"])
    );
    assert_eq!(changes.pages[0].text, None);

    let not: VersionChanges = decode(
        r#"
        {"node":"A/B","document":{"name":"a.png","file":"/x/a.png","number":null,"of":null,"date":"2026-12-10T10:00:00.000Z"},"against":null,
         "compared":false,"reason":"nothing before it","unit":null,"parts":0,"same":0,"changed":0,"added":0,"noText":0,"note":null,"paged":false,"pair":null,"removed":[],"pages":[]}
        "#,
    );
    assert!(!not.compared && not.steps().is_empty() && not.reason.as_deref() == Some("nothing before it"));

    // Two files of pages without text: not compared, every page is a step, with its pictures when asked.
    let scans: VersionChanges = decode(
        r#"
        {"node":"A/B","document":{"name":"s2.pdf","file":"/x/s2.pdf","number":2,"of":2,"date":"2026-12-10T10:00:00.000Z"},
         "against":{"name":"s1.pdf","file":"/x/s1.pdf","number":1,"of":2,"date":"2026-12-09T10:00:00.000Z"},
         "compared":false,"reason":"no text","unit":"page","parts":2,"same":0,"changed":0,"added":0,"noText":2,"note":null,"paged":true,"pair":{"page":2,"was":1,"title":"B","wasTitle":"A","text":"b","before":"a","cut":false,"words":[{"kind":"removed","text":"a"},{"kind":"added","text":"b"}],"picture":"/t/a/page-002.png","pictureBefore":"/t/b/page-001.png"},"removed":[],
         "pages":[{"page":1,"title":"","state":"unknown","was":1,"empty":true,"picture":"/t/a/page-001.png","pictureBefore":"/t/b/page-001.png"},
                  {"page":2,"title":"","state":"unknown","was":null,"empty":true}]}
        "#,
    );
    assert!(scans.paged && scans.steps() == [Step::Part(1), Step::Part(2)]);
    let pair = scans.pair.as_ref().expect("a pair");
    assert!(pair.was == 1 && pair.words.len() == 2 && pair.picture_before.as_deref() == Some("/t/b/page-001.png"));
    assert!(scans.pages[0].picture_before.as_deref() == Some("/t/b/page-001.png") && scans.pages[1].picture.is_none());
}

#[test]
fn narrows_by_every_word_of_the_path() {
    let folders = [
        MailboxFolder::new("Inbox", "Inbox", 0),
        MailboxFolder::new("Inbox/Projects/Alpha", "Alpha", 2),
        MailboxFolder::new("Archive/Πρόταση Alpha", "Πρόταση Alpha", 1),
    ];
    assert_eq!(MailboxFolder::matching(&folders, "").len(), 3);
    assert_eq!(
        MailboxFolder::matching(&folders, "inbox alpha").into_iter().map(|f| f.path).collect::<Vec<_>>(),
        ["Inbox/Projects/Alpha"]
    );
    assert_eq!(MailboxFolder::matching(&folders, "προταση").into_iter().map(|f| f.name).collect::<Vec<_>>(), ["Πρόταση Alpha"]);
    assert!(MailboxFolder::matching(&folders, "beta").is_empty());
    assert_eq!(
        MailboxPath::name("Inbox/__Υπό παρακολούθηση (Claude Code)/Vendor — AI Strategy"),
        "Vendor — AI Strategy"
    );
    assert_eq!(
        MailboxPath::parent("Inbox/__Υπό παρακολούθηση (Claude Code)/Vendor — AI Strategy").as_deref(),
        Some("Inbox/__Υπό παρακολούθηση (Claude Code)")
    );
    assert_eq!(MailboxPath::parent("Inbox"), None);
}

#[test]
fn decodes_what_gather_would_move() {
    let json = r#"{"node":"Bank/X","folder":"Inbox/X","toMove":[{"key":"k1","subject":"Offer","from":null,"sent":"2026-11-02T09:15:00Z","currentFolder":"Inbox"}],"alreadyThere":2,"notInMailbox":[],"moved":[],"failed":[{"key":"k2","subject":"Re","from":null,"sent":null,"error":"denied"}]}"#;
    let answer: GatherAnswer = decode(json);
    assert_eq!(answer.to_move.iter().map(|r| r.subject.as_str()).collect::<Vec<_>>(), ["Offer"]);
    assert_eq!(answer.already_there, 2);
    assert_eq!(answer.to_move.first().and_then(|r| r.current_folder.as_deref()), Some("Inbox"));
    assert_eq!(answer.failed.first().and_then(|r| r.error.as_deref()), Some("denied"));
}

/// `prompt list` (P-203): what the assistant offers is what is in use, for a node or for the whole tree.
#[test]
fn the_prompts_offered_are_the_ones_in_use_for_the_node_or_the_tree() {
    let json = r#"
    {"level":"project","node":"abc","path":"Clients/Alpha","title":"Alpha","off":["open-items"],"prompts":[
      {"name":"no-activity","title":"Which?","text":"Which?","level":"builtin","node":null,"nodeTitle":null,"nodePath":null,"for":"tree","own":false,"off":false,"offAt":null,"replaced":false,"show":null,"shown":true},
      {"name":"evaluate","title":"Evaluate","text":"Evaluate it.","level":"builtin","node":null,"nodeTitle":null,"nodePath":null,"for":"node","own":false,"off":true,"offAt":"app","replaced":false,"show":null,"shown":true},
      {"name":"open-items","title":"Open","text":"Open?","level":"builtin","node":null,"nodeTitle":null,"nodePath":null,"for":"node","own":false,"off":true,"offAt":"Clients/Alpha","replaced":false,"show":null,"shown":true},
      {"name":"weekly","title":"Weekly","text":"The week.","level":"app","node":null,"nodeTitle":null,"nodePath":null,"for":null,"own":false,"off":false,"offAt":null,"replaced":true,"show":null,"shown":true},
      {"name":"brief","title":"Brief","text":"Brief it.","level":"collection","node":"col","nodeTitle":"Clients","nodePath":"Clients","for":null,"own":false,"off":false,"offAt":null,"replaced":false,"show":null,"shown":true},
      {"name":"Weekly","title":"Weekly for Alpha","text":"Alpha's week.","level":"project","node":"abc","nodeTitle":"Alpha","nodePath":"Clients/Alpha","for":null,"own":true,"off":false,"offAt":null,"replaced":false,"show":null,"shown":true},
      {"name":"portfolio","title":"Portfolio","text":"Across.","level":"app","node":null,"nodeTitle":null,"nodePath":null,"for":null,"own":false,"off":false,"offAt":null,"replaced":false,"show":["collection"],"shown":false}
    ]}
    "#;
    let list: PromptList = decode(json);
    let names = |prompts: Vec<PromptItem>| prompts.into_iter().map(|p| p.name).collect::<Vec<_>>();
    assert_eq!(names(list.offered(true)), ["brief", "Weekly"]);
    assert_eq!(names(list.offered(false)), ["no-activity", "brief", "Weekly"]);
    assert_eq!(names(list.own()), ["Weekly"]);
    // A prompt of the application shown only in project collections is not offered at a project, nor listed in its settings.
    assert_eq!(list.inherited().len(), 5);
    assert!(list.prompts[6].shows_in_collections() && !list.prompts[6].shows_in_projects());
    assert_eq!(list.prompts[4].source(), "Clients");
    assert_eq!(list.prompts[0].source(), "Built-in");
    // Switched off here can be switched on here; switched off above cannot.
    assert!(list.switched_off_here(&list.prompts[2]));
    assert!(!list.switched_off_here(&list.prompts[1]));
}

/// `assistant tools` (P-213): the tools by group, the search, and what to switch for a wanted set.
#[test]
fn the_assistants_tools_are_grouped_searched_and_switched() {
    let json = r#"
    {"tools":[
      {"name":"tree","group":"The tree and its nodes","description":"The tree of nodes under a node. With ids.","changes":false,"off":false},
      {"name":"add_note","group":"The tree and its nodes","description":"Add a short dated note to a node.","changes":true,"off":true},
      {"name":"send_email","group":"Writing and sending emails","description":"Send a draft. Asked every time.","changes":true,"off":false}],
     "off":["add_note"],"unknown":["old_tool"],"file":"/x/.env"}
    "#;
    let list: AssistantTools = decode(json);
    let titles = |groups: Vec<ToolGroup>| groups.into_iter().map(|g| g.title).collect::<Vec<_>>();
    let names = |groups: Vec<ToolGroup>| {
        groups.into_iter().map(|g| g.tools.into_iter().map(|t| t.name).collect::<Vec<_>>()).collect::<Vec<_>>()
    };
    assert_eq!(titles(list.groups("")), ["The tree and its nodes", "Writing and sending emails"]);
    assert_eq!(names(list.groups("")), [vec!["tree", "add_note"], vec!["send_email"]]);
    assert_eq!(names(list.groups("add note")), [vec!["add_note"]]);
    assert_eq!(names(list.groups("SENDING")), [vec!["send_email"]]);
    assert!(list.groups("nothing like it").is_empty());
    assert_eq!(list.tools[0].summary(), "The tree of nodes under a node.");
    assert_eq!(list.tools[1].summary(), "Add a short dated note to a node.");
    assert_eq!(list.unknown, ["old_tool"]);
    let wanted = |names: &[&str]| names.iter().map(|n| n.to_string()).collect::<HashSet<_>>();
    let change = list.change(&wanted(&["send_email", "tree"]));
    assert!(change.disable == ["tree", "send_email"] && change.enable == ["add_note"]);
    let same = list.change(&wanted(&["add_note"]));
    assert!(same.disable.is_empty() && same.enable.is_empty());
}
