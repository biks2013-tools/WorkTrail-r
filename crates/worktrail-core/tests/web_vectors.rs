//! The web's pure parts against what upstream's built code makes of the same inputs (tests/vectors/web.json,
//! written by test_scripts/make-web-vectors.mjs): which addresses are public, the text of an HTML page, how an
//! address of the web is read, and the text of bytes in a named encoding. Among them the inputs of upstream's own
//! test "the web: which addresses are public, and the text of a page".

use serde_json::Value;
use worktrail_core::ops::web::parts;

fn vectors() -> Value {
    serde_json::from_str(include_str!("vectors/web.json")).expect("the vectors are JSON")
}

fn text<'a>(value: &'a Value, key: &str) -> &'a str {
    value[key].as_str().unwrap_or_else(|| panic!("{key} of {value}"))
}

#[test]
fn addresses_are_public_or_not_as_upstream_says() {
    let all = vectors();
    let all = all["addresses"].as_array().unwrap();
    assert!(all.len() > 100);
    let wrong: Vec<String> = all.iter().filter(|pair| parts::public_address(pair[0].as_str().unwrap()) != pair[1].as_bool().unwrap()).map(|pair| pair.to_string()).collect();
    assert!(wrong.is_empty(), "{wrong:#?}");
}

#[test]
fn upstream_s_own_test_of_addresses_and_of_a_page() {
    for a in ["8.8.8.8", "93.184.216.34", "2606:4700:4700::1111", "::ffff:8.8.8.8"] {
        assert!(parts::public_address(a), "{a}");
    }
    for a in [
        "127.0.0.1", "10.1.2.3", "172.16.0.1", "172.31.255.255", "192.168.0.1", "169.254.169.254", "100.64.0.1", "0.0.0.0", "224.0.0.1", "255.255.255.255", "::1", "::", "fe80::1", "fc00::1", "fd12:3456::1", "ff02::1",
        "::ffff:10.0.0.1", "::ffff:127.0.0.1", "not an address", "",
    ] {
        assert!(!parts::public_address(a), "{a}");
    }
    let (title, text) = parts::html_text(
        "<title> A &lt;b&gt; </title><body><h2>One</h2><table><tr><td>a</td><td>b</td></tr></table><a href=\"//other.example/x\">go</a> <a href=\"#top\">top</a> <a href=\"mailto:a@b.c\">mail</a><noscript>no</noscript>&#x391;&#946;&unknown;</body>",
        "https://site.example/dir/page",
    );
    assert_eq!(title, "A <b>");
    assert_eq!(text, "## One\n\na | b |\n\n[go](https://other.example/x) top mail Αβ&unknown;");
}

#[test]
fn the_text_of_a_page_is_upstream_s() {
    let all = vectors();
    let all = all["pages"].as_array().unwrap();
    assert!(all.len() > 100);
    let mut wrong = Vec::new();
    for page in all {
        assert!(page.get("throws").is_none(), "upstream threw: {page}");
        let (title, made) = parts::html_text(text(page, "html"), text(page, "base"));
        if title != text(page, "title") || made != text(page, "text") {
            wrong.push(format!("html: {:?}\nbase: {}\n theirs: {:?} / {:?}\n   mine: {:?} / {:?}", text(page, "html"), text(page, "base"), text(page, "title"), text(page, "text"), title, made));
        }
    }
    assert!(wrong.is_empty(), "{} of {} differ:\n{}", wrong.len(), all.len(), wrong.join("\n\n"));
}

#[test]
fn an_address_of_the_web_is_read_as_javascript_reads_it() {
    let all = vectors();
    let all = all["urls"].as_array().unwrap();
    let mut wrong = Vec::new();
    for case in all {
        let mine = parts::url_parts(text(case, "given"), case["base"].as_str());
        let theirs = case["url"].as_object().map(|u| ["protocol", "username", "password", "hostname", "port", "pathname", "href"].map(|key| u[key].as_str().unwrap().to_string()));
        if mine != theirs {
            wrong.push(format!("{:?} on {}\n theirs: {theirs:?}\n   mine: {mine:?}", text(case, "given"), case["base"]));
        }
    }
    assert!(wrong.is_empty(), "{} of {} differ:\n{}", wrong.len(), all.len(), wrong.join("\n\n"));
}

#[test]
fn bytes_in_a_named_encoding_become_the_text_upstream_reads() {
    let all = vectors();
    let all = all["texts"].as_array().unwrap();
    let mut wrong = Vec::new();
    for case in all {
        let hex = text(case, "bytes");
        let bytes: Vec<u8> = (0..hex.len() / 2).map(|i| u8::from_str_radix(&hex[2 * i..2 * i + 2], 16).unwrap()).collect();
        let mine = parts::text_of(&bytes, case["label"].as_str());
        if mine != text(case, "text") {
            wrong.push(format!("{} {hex}\n theirs: {:?}\n   mine: {mine:?}", case["label"], text(case, "text")));
        }
    }
    assert!(wrong.is_empty(), "{} of {} differ:\n{}", wrong.len(), all.len(), wrong.join("\n\n"));
}
