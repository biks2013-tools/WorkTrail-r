//! The parts of workstreams and of the story that must be upstream's to the letter, against what upstream's
//! built code makes of the same inputs (tests/vectors/story.json, written by test_scripts/make-story-vectors.mjs):
//! the versions of a node's files with their ids, the version ending of a name, the address of an email in
//! Outlook on the web, and a chapter's text as the page writes it.

use serde_json::Value;
use worktrail_core::ops::workstreams::parts;

fn vectors() -> Value {
    serde_json::from_str(include_str!("vectors/story.json")).expect("the vectors are JSON")
}

#[test]
fn versions_are_upstream_s_with_the_same_ids_links_and_changes() {
    let all = vectors();
    let cases = all["lineage"].as_array().unwrap();
    assert!(cases.len() > 90);
    let mut versions = 0;
    for (n, case) in cases.iter().enumerate() {
        let made = parts::lineage(&case[0]);
        let (made, wanted) = (made.as_array().unwrap(), case[1].as_array().unwrap());
        assert_eq!(made.iter().map(|v| &v["id"]).collect::<Vec<_>>(), wanted.iter().map(|v| &v["id"]).collect::<Vec<_>>(), "the ids of case {n}");
        for (m, w) in made.iter().zip(wanted) {
            for key in ["name", "label", "first", "pages", "formats", "links", "changes", "sightings", "text"] {
                assert_eq!(m[key], w[key], "{key} of version {} of case {n}", w["id"]);
            }
            versions += 1;
        }
    }
    assert!(versions > 500, "{versions}");
}

#[test]
fn the_version_ending_of_a_name() {
    let all = vectors();
    let wrong: Vec<String> = all["labels"].as_array().unwrap().iter().filter(|pair| parts::version_label(pair[0].as_str().unwrap()) != pair[1].as_str().unwrap()).map(|pair| format!("{pair} -> {}", parts::version_label(pair[0].as_str().unwrap()))).collect();
    assert!(wrong.is_empty(), "{wrong:#?}");
}

#[test]
fn the_address_of_an_email_in_outlook_on_the_web() {
    let all = vectors();
    let links = all["links"].as_array().unwrap();
    assert!(links.len() > 100);
    let wrong: Vec<String> = links.iter().filter(|pair| parts::email_web_link(&pair[0]).map(Value::String).unwrap_or(Value::Null) != pair[1]).map(|pair| format!("{pair} -> {:?}", parts::email_web_link(&pair[0]))).collect();
    assert!(wrong.is_empty(), "{wrong:#?}");
    // Only https, whatever was kept.
    for pair in links {
        if let Some(address) = parts::email_web_link(&pair[0]) {
            assert!(address.starts_with("https://"), "{address}");
        }
    }
}

#[test]
fn a_chapter_s_text_as_the_page_writes_it() {
    // The days and times of the vectors are those of one zone; this test file has no other test that reads the time.
    unsafe { std::env::set_var("TZ", "Europe/Athens") };
    let all = vectors();
    let references = all["references"].as_array().unwrap();
    for pair in all["html"].as_array().unwrap() {
        let text = pair[0].as_str().unwrap();
        let refs: Vec<Value> = if text.starts_with("two of one name") {
            let mut later = references[0].clone();
            later["title"] = Value::String("The later one".into());
            vec![references[0].clone(), later]
        } else {
            references.clone()
        };
        assert_eq!(parts::story_html(text, &refs), pair[1].as_str().unwrap(), "the text {text:?}");
    }
}

#[test]
fn nothing_of_a_chapter_s_text_becomes_html_of_its_own() {
    let reference: Value = serde_json::json!({ "ref": "email:k", "kind": "email", "title": "<img src=x onerror=1>", "email": "k\"><script>", "from": "<b>", "date": null, "missing": false });
    let made = parts::story_html("<script>alert(1)</script> [x](javascript:alert(1)) <a href=\"https://evil.example\">y</a> [[email:k|<i>words</i>]] ![p](https://evil.example/p.png)", &[reference]);
    // What was written as HTML is there as its words only: no tag of it is a tag of the page.
    for tag in ["<script", "<img", "<i>", "<a href", "<b>", " href=\"", " src=\""] {
        assert!(!made.contains(tag), "{tag} in {made}");
    }
    // The only link is the reference's own, and it asks the app, not the network.
    assert_eq!(made.matches("<a ").count(), 1, "{made}");
    assert!(made.contains("data-email=\"k&quot;&gt;&lt;script&gt;\""), "{made}");
}
