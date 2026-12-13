//! Port of src/storyPage.ts: the page of a node's story (`story page`): one HTML file with the chapters in the
//! order of time, each reference a link to its email, file or version, and under each chapter what it leans on
//! and what of its days it does not cite. Written in the tool's folder (`stories/<node id>/index.html`), never
//! in the node.
//!
//! The text of a story is written by a model that read emails: it is not trusted. Everything of it is escaped;
//! the only links the page makes are the story's own references, to what `story show` found in the node; any
//! other link, picture or HTML in the text is shown as the words it is. The page asks the network for nothing.
//! The app answers a click only for what this command listed.
//!
//! The page's style and script are upstream's own, taken from the page upstream writes
//! (test_scripts/extract-page-templates.mjs), never typed again.

use crate::errors::Result;
use crate::paths::{join, join_all};
use crate::settings::{js_string, private_dir, private_file, truthy};
use crate::store::TreeNode;
use crate::text::{is_js_space, js_re, js_trim, utf16_len};
use serde_json::{Value, json};
use std::collections::HashMap;
use worktrail_contract::Object;

const CSS: &str = include_str!("pages/story.css");
const SCRIPT: &str = include_str!("pages/story.js");
const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sept", "Oct", "Nov", "Dec"];

fn esc(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;").replace('\'', "&#39;")
}

/// A day as upstream's `toLocaleDateString("en-GB", …)` writes it, in the machine's own time: "5 Sept 2026".
fn day(iso: &str) -> String {
    if iso.is_empty() {
        return String::new();
    }
    let read = if utf16_len(iso) == 10 { crate::dates::parse_ms(&format!("{iso}T12:00:00Z")) } else { crate::dates::parse_ms(iso) };
    match read.and_then(crate::dates::local) {
        Some(at) => format!("{} {} {}", at.day(), MONTHS[(at.month() - 1) as usize], at.year()),
        None => iso.to_string(),
    }
}

fn moment(iso: &str) -> String {
    if iso.is_empty() {
        return String::new();
    }
    match crate::dates::parse_ms(iso).and_then(crate::dates::local) {
        Some(at) => format!("{}, {:02}:{:02}", day(iso), at.hour(), at.minute()),
        None => iso.to_string(),
    }
}

fn sign(kind: &str) -> &'static str {
    match kind {
        "email" => "✉",
        "file" => "📎",
        "version" => "◆",
        _ => "▤",
    }
}

fn name_of(language: &str) -> Option<&'static str> {
    match language {
        "en" => Some("English"),
        "el" => Some("Greek"),
        _ => None,
    }
}

fn own_name_of(language: &str) -> Option<&'static str> {
    match language {
        "en" => Some("English"),
        "el" => Some("Ελληνικά"),
        _ => None,
    }
}

#[derive(Clone)]
struct Step {
    id: String,
    name: String,
    first: String,
    /// Versions of the document between the two that the story does not mention.
    passed: usize,
}

struct Place {
    earlier: Option<Step>,
    later: Option<Step>,
    place: usize,
    all: usize,
}

/// A document through the story: where the reader goes from a link to one of its versions. Each version the story
/// points to has one place in the running text, its first mention in the language shown; from every link to a
/// version, an arrow leads to the place of the version before it and one to the place of the version after it.
struct Trail {
    language: String,
    steps: HashMap<String, Place>,
    /// The versions whose first mention was already written.
    placed: Vec<String>,
}

/// A text of an answer: "" when it is not there or null.
fn s<'a>(value: &'a Value, key: &str) -> &'a str {
    value.get(key).and_then(Value::as_str).unwrap_or("")
}

fn list<'a>(value: &'a Value, key: &str) -> &'a [Value] {
    value.get(key).and_then(Value::as_array).map_or(&[], Vec::as_slice)
}

fn n(value: &Value, key: &str) -> i64 {
    value.get(key).and_then(Value::as_i64).unwrap_or(0)
}

fn yes(value: &Value, key: &str) -> bool {
    value.get(key).is_some_and(truthy)
}

fn trail_of(view: &Value) -> Trail {
    let mut steps = HashMap::new();
    for l in list(view, "lines") {
        let versions = list(l, "versions");
        let cited: Vec<(usize, &Value)> = versions.iter().enumerate().filter(|(_, v)| yes(v, "cited")).collect();
        for (i, (at, v)) in cited.iter().enumerate() {
            let step = |u: Option<&(usize, &Value)>| u.map(|(un, u)| Step { id: s(u, "id").to_string(), name: s(u, "name").to_string(), first: s(u, "first").to_string(), passed: un.abs_diff(*at) - 1 });
            let earlier = if i == 0 { None } else { step(cited.get(i - 1)) };
            steps.insert(s(v, "id").to_string(), Place { earlier, later: step(cited.get(i + 1)), place: at + 1, all: versions.len() });
        }
    }
    Trail { language: s(view, "language").to_string(), steps, placed: Vec::new() }
}

fn spot(language: &str, version: &str) -> String {
    format!("v-{language}-{version}")
}

/// What is set while a page is written.
struct Writer<'a> {
    /// Set while a page is written to be carried away (`story export`): the address of each email in Outlook on
    /// the web, by email key. A reference then is an ordinary link to its email there, or plain words when it has
    /// none; nothing in such a page asks the app for anything.
    web: Option<&'a HashMap<String, String>>,
    trail: Option<Trail>,
}

impl Writer<'_> {
    /// What goes around a link to a version of a document that has other versions in the story: the place's name,
    /// when this is the version's first mention in the text, and the arrows. They stand beside the link, not in
    /// it: a click on one moves in the page and opens nothing.
    fn hops(&mut self, r: &Value, in_text: bool) -> (String, String) {
        let version = s(r, "version");
        let Some(trail) = self.trail.as_mut().filter(|t| !version.is_empty() && t.steps.contains_key(version)) else {
            return (String::new(), String::new());
        };
        let mut id = String::new();
        if in_text && !trail.placed.iter().any(|p| p == version) {
            trail.placed.push(version.to_string());
            id = format!(" id=\"{}\"", esc(&spot(&trail.language, version)));
        }
        let step = &trail.steps[version];
        let place = format!("version {} of {} of this document", step.place, step.all);
        let arrow = |to: &Option<Step>, sign: &str, word: &str| -> String {
            let Some(to) = to else { return String::new() };
            let between = if to.passed > 0 { format!(" ({} version{} in between {} not in the narrative)", to.passed, if to.passed == 1 { "" } else { "s" }, if to.passed == 1 { "is" } else { "are" }) } else { String::new() };
            let title = format!("{word} version in the narrative: {} · {}{between}. This is {place}.", to.name, moment(&to.first));
            format!("<a data-go=\"{}\" title=\"{}\">{sign}</a>", esc(&spot(&trail.language, &to.id)), esc(&title))
        };
        let arrows = arrow(&step.earlier, "‹", "Earlier") + &arrow(&step.later, "›", "Later");
        (id, if arrows.is_empty() { String::new() } else { format!("\u{2060}<span class=\"hop\">{arrows}</span>") })
    }

    /// A reference as a link: what a click asks of the app is in its data, what it is in its tip.
    fn chip(&mut self, r: &Value, words: Option<&str>, in_text: bool) -> String {
        let (kind, title) = (s(r, "kind"), s(r, "title"));
        let label = esc(words.map(js_trim).filter(|w| !w.is_empty()).unwrap_or(title));
        let from = Some(s(r, "from")).filter(|f| !f.is_empty()).map(|f| format!("from {f}")).unwrap_or_default();
        let tip = esc(&[title.to_string(), from, moment(s(r, "date"))].into_iter().filter(|part| !part.is_empty()).collect::<Vec<_>>().join(" · "));
        let sign = sign(kind);
        if yes(r, "missing") {
            return format!("<span class=\"ref gone\" title=\"{}: no longer in the node\">{sign} {label}</span>", esc(title));
        }
        let (hop_id, arrows) = self.hops(r, in_text);
        let (email, file, version) = (s(r, "email"), s(r, "file"), s(r, "version"));
        if let Some(web) = self.web {
            let address = Some(email).filter(|e| !e.is_empty()).and_then(|e| web.get(e));
            let what = if kind == "email" { tip } else { format!("{tip}{}", if address.is_some_and(|a| !a.is_empty()) { " · opens the email it came with" } else { "" }) };
            let link = match address.filter(|a| !a.is_empty()) {
                Some(address) => format!("<a class=\"ref {kind}\"{hop_id} href=\"{}\" target=\"_blank\" rel=\"noopener noreferrer\" title=\"{what}\">{sign} {label}</a>", esc(address)),
                None => format!("<span class=\"ref {kind} still\"{hop_id} title=\"{what}\">{sign} {label}</span>"),
            };
            return link + &arrows;
        }
        let attr = |name: &str, value: &str| if value.is_empty() { String::new() } else { format!(" {name}=\"{}\"", esc(value)) };
        let ask = match kind {
            "email" => format!("data-email=\"{}\"", esc(email)),
            "version" => format!("data-version=\"{}\"{}", esc(version), attr("data-open", file)),
            _ => format!("data-open=\"{}\"{}{}", esc(file), attr("data-email", email), attr("data-version", version)),
        };
        let mark = |name: &str, key: &str| match r.get(key) {
            None | Some(Value::Null) => String::new(),
            Some(value) => format!(" {name}=\"{}\"", if truthy(value) { 1 } else { 0 }),
        };
        let marks = mark("data-doc", "document") + &mark("data-arc", "archived") + &mark("data-dh", "documentArchived") + &mark("data-hid", "hidden");
        let classes = format!("{}{}{}", if yes(r, "document") { " isdoc" } else { "" }, if yes(r, "archived") || yes(r, "documentArchived") { " hist" } else { "" }, if yes(r, "hidden") { " off" } else { "" });
        format!("<a class=\"ref {kind}{classes}\"{hop_id} {ask}{marks} title=\"{tip}\">{sign} {label}</a>{arrows}")
    }

    fn line(&mut self, text: &str, refs: &[Value]) -> String {
        let text = bare_references(text);
        let mut out = String::new();
        let mut at = 0;
        for m in js_re!(r"\[\[(email|file|version|doc):([^\]|]+?)(?:\|([^\]]*))?\]\]").captures_iter(&text) {
            let whole = m.get(0).expect("the whole match");
            out += &inline(&text[at..whole.start()]);
            let key = format!("{}:{}", &m[1], js_trim(&m[2]));
            let words = m.get(3).map(|g| g.as_str());
            out += &match refs.iter().find(|r| s(r, "ref") == key) {
                Some(found) => self.chip(found, words, true),
                None => inline(words.unwrap_or(&m[2])),
            };
            at = whole.end();
        }
        out + &inline(&text[at..])
    }

    /// The Markdown a story may hold: headings, paragraphs, lists, quotes. Nothing of it becomes HTML of its own.
    fn story_html(&mut self, text: &str, references: &[Value]) -> String {
        // The references by what they are written as; of two of the same, the last.
        let refs: Vec<Value> = references.iter().rev().fold(Vec::new(), |mut kept: Vec<Value>, r| {
            if !kept.iter().any(|k| s(k, "ref") == s(r, "ref")) {
                kept.push(r.clone());
            }
            kept
        });
        let mut out: Vec<String> = Vec::new();
        let mut para: Vec<String> = Vec::new();
        let mut listed: Option<&'static str> = None;
        macro_rules! close {
            () => {
                if !para.is_empty() {
                    let joined = para.join(" ");
                    out.push(format!("<p>{}</p>", self.line(&joined, &refs)));
                }
                para.clear();
                if let Some(kind) = listed.take() {
                    out.push(format!("</{kind}>"));
                }
            };
        }
        // In upstream's patterns "." stops at an end of line of any kind.
        const DOT: &str = r"[^\n\r\u{2028}\u{2029}]";
        for raw in text.split('\n') {
            let raw = raw.strip_suffix('\r').unwrap_or(raw);
            let row = raw.trim_end_matches(is_js_space);
            let head = js_re!(format!(r"^(#{{1,4}}){{S}}+({DOT}*)$")).captures(row);
            let item = js_re!(format!(r"^{{S}}*(?:[-*•]|([0-9]+)[.)]){{S}}+({DOT}*)$")).captures(row);
            let quote = js_re!(format!(r"^>{{S}}?({DOT}*)$")).captures(row);
            if js_trim(row).is_empty() {
                close!();
            } else if let Some(head) = head {
                close!();
                out.push(format!("<h4>{}</h4>", self.line(&head[2], &refs)));
            } else if let Some(item) = item {
                let kind = if item.get(1).is_some() { "ol" } else { "ul" };
                if !para.is_empty() || listed.is_some_and(|l| l != kind) {
                    close!();
                }
                if listed.is_none() {
                    out.push(format!("<{kind}>"));
                }
                listed = Some(kind);
                out.push(format!("<li>{}</li>", self.line(&item[2], &refs)));
            } else if let Some(quote) = quote {
                close!();
                out.push(format!("<blockquote>{}</blockquote>", self.line(&quote[1], &refs)));
            } else if listed.is_some() {
                // A line under a list item goes on with it.
                let more = self.line(js_trim(row), &refs);
                if let Some(last) = out.last_mut() {
                    let open = last.strip_suffix("</li>").unwrap_or(last).to_string();
                    *last = format!("{open} {more}</li>");
                }
            } else {
                para.push(js_trim(row).to_string());
            }
        }
        close!();
        out.join("\n")
    }
}

/// Emphasis put around a reference would be left as asterisks: a reference is a link already. Upstream's
/// /(\*{1,2}|_{1,2})(\[\[[^\]]+\]\])\1/g, by hand: the same mark before and after.
fn bare_references(text: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    'scan: while let Some(first) = rest.chars().next() {
        if first == '*' || first == '_' {
            for count in [2, 1] {
                let mark = first.to_string().repeat(count);
                let Some(after) = rest.strip_prefix(mark.as_str()).and_then(|r| r.strip_prefix("[[")) else { continue };
                let Some(end) = after.find(']') else { continue };
                if end == 0 || !after[end..].starts_with("]]") || !after[end + 2..].starts_with(mark.as_str()) {
                    continue;
                }
                out += &rest[count..count + 2 + end + 2];
                rest = &rest[count + 2 + end + 2 + count..];
                continue 'scan;
            }
        }
        out.push(first);
        rest = &rest[first.len_utf8()..];
    }
    out
}

fn is_word(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

/// Upstream's /(^|[^M\w])M([^M\s][^M]*)M(?!\w)/g with "$1<i>$2</i>", by hand, for the mark M ("*" or "_").
fn italics(text: &str, mark: char) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::new();
    let mut i = 0;
    while i < chars.len() {
        // Where the mark may stand: at the very start, or after one character that is neither the mark nor of a word.
        let starts = [(i == 0).then_some(i), (chars[i] != mark && !is_word(chars[i])).then_some(i + 1)];
        let found = starts.into_iter().flatten().find_map(|open| {
            if chars.get(open) != Some(&mark) {
                return None;
            }
            let first = *chars.get(open + 1)?;
            if first == mark || is_js_space(first) {
                return None;
            }
            let close = (open + 2..chars.len()).find(|at| chars[*at] == mark)?;
            (!chars.get(close + 1).is_some_and(|c| is_word(*c))).then_some((open, close))
        });
        match found {
            Some((open, close)) => {
                out.extend(&chars[i..open]);
                out += "<i>";
                out.extend(&chars[open + 1..close]);
                out += "</i>";
                i = close + 1;
            }
            None => {
                out.push(chars[i]);
                i += 1;
            }
        }
    }
    out
}

/// Bold, italic and code of a piece of text that holds no reference; a Markdown link is left as its words.
fn inline(text: &str) -> String {
    let words = js_re!(r"!?\[([^\]]*)\]\([^)]*\)").replace_all(text, "${1}");
    let escaped = esc(&words);
    let coded = js_re!(r"`([^`]+)`").replace_all(&escaped, "<code>${1}</code>");
    let bold = js_re!(r"\*\*([^*]+)\*\*").replace_all(&coded, "<b>${1}</b>");
    italics(&italics(&bold, '*'), '_')
}

struct Made {
    html: String,
    said: Object,
    /// The references of every language shown that lead somewhere.
    references: Vec<Value>,
}

fn plural(count: i64) -> &'static str {
    if count == 1 { "" } else { "s" }
}

fn render(node: &TreeNode, views: &[Value], web: Option<&HashMap<String, String>>, language: Option<&str>, now: &str) -> Made {
    let mut writer = Writer { web, trail: None };
    let lang = |v: &Value| v.get("language").filter(|l| !l.is_null()).map(|l| js_string(Some(l)));
    let view = views.iter().find(|v| v.get("language") == v.get("original")).unwrap_or(&views[0]);
    let shown: Vec<&Value> = if yes(view, "written") { views.iter().filter(|v| lang(v).is_some()).collect() } else { vec![view] };
    let cv = &view["coverage"];
    let tag = |v: &Value| esc(&lang(v).unwrap_or_default());
    let named = |language: &Value| -> String { name_of(s(&json!({ "l": language }), "l")).map(str::to_string).unwrap_or_else(|| js_string(Some(language))) };
    let chapters = list(view, "chapters");
    let nav = chapters
        .iter()
        .enumerate()
        .map(|(at, c)| {
            let titles: String = shown.iter().map(|v| format!("<b data-l=\"{}\">{}</b>", tag(v), esc(list(v, "chapters").get(at).map_or(s(c, "title"), |mine| s(mine, "title"))))).collect();
            format!("<a data-go=\"c-{}\">{titles}<small>{} – {} · {} email{}</small></a>", esc(s(c, "id")), esc(&day(s(c, "from"))), esc(&day(s(c, "to"))), n(c, "emails"), plural(n(c, "emails")))
        })
        .collect::<Vec<_>>()
        .join("\n");
    let mut trails: Vec<Option<Trail>> = shown.iter().map(|v| Some(trail_of(v))).collect();
    let mut sections: Vec<String> = Vec::new();
    for (at, c) in chapters.iter().enumerate() {
        let uncited = list(c, "uncited")
            .iter()
            .map(|u| {
                let address = web.and_then(|web| web.get(s(u, "key"))).filter(|a| !a.is_empty());
                let open = match address {
                    Some(address) => format!("a href=\"{}\" target=\"_blank\" rel=\"noopener noreferrer\"", esc(address)),
                    None => "div".to_string(),
                };
                let ask = if web.is_some() { String::new() } else { format!(" data-email=\"{}\"", esc(s(u, "key"))) };
                format!(
                    "<{open} class=\"row{}\"{ask} title=\"{}\"><span class=\"d\">{}</span><span class=\"s\">{}{}</span><span class=\"f\">{}</span></{}>",
                    if yes(u, "hidden") { " off" } else { "" },
                    esc(s(u, "subject")),
                    esc(&moment(s(u, "sent"))),
                    esc(s(u, "subject")),
                    if yes(u, "hidden") { " (hidden)" } else { "" },
                    esc(s(u, "from")),
                    if address.is_some() { "a" } else { "div" }
                )
            })
            .collect::<Vec<_>>()
            .join("\n");
        let mut told: Vec<String> = Vec::new();
        for (which, v) in shown.iter().enumerate() {
            writer.trail = trails[which].take();
            let mine = list(v, "chapters").get(at).unwrap_or(c);
            let references = list(mine, "references");
            let leans: Vec<&Value> = references.iter().filter(|r| !yes(r, "missing")).collect();
            let gone = references.len() - leans.len();
            let (this, first) = (named(&v["language"]), named(&v["original"]));
            let state = if !yes(mine, "translated") {
                format!("<div class=\"note\">Not in {this} yet: shown in {first}.</div>")
            } else if yes(mine, "stale") {
                format!("<div class=\"note\">This {this} text was written before the {first} one last changed.</div>")
            } else {
                String::new()
            };
            let text = writer.story_html(s(mine, "text"), references);
            let chips = leans.iter().map(|r| writer.chip(r, None, false)).collect::<Vec<_>>().join(" ");
            told.push(format!(
                "<div data-l=\"{}\"><h3>{}</h3><div class=\"when\">{} – {} · written {}</div>{state}\n{text}\n<details><summary>What this chapter points to ({}){}</summary><p style=\"margin-top:8px;line-height:2\">{chips}</p></details></div>",
                tag(v),
                esc(s(mine, "title")),
                esc(&day(s(c, "from"))),
                esc(&day(s(c, "to"))),
                esc(&day(s(c, "saved"))),
                leans.len(),
                if gone > 0 { format!(" · {gone} no longer in the node") } else { String::new() }
            ));
            trails[which] = writer.trail.take();
        }
        let (emails, cited, left) = (n(c, "emails"), n(c, "cited"), list(c, "uncited").len());
        let mail = if emails > 0 {
            format!("<details><summary>{cited} of the {emails} email{} of these days are cited{}</summary>{uncited}</details>", plural(emails), if left > 0 { format!(" · {left} are not") } else { String::new() })
        } else {
            String::new()
        };
        sections.push(format!("<section id=\"c-{}\">{}\n{mail}\n</section>", esc(s(c, "id")), told.join("\n")));
    }
    let written = yes(view, "written");
    let (after, outside) = (n(cv, "after"), n(cv, "outside"));
    let mut notes: Vec<String> = Vec::new();
    if written && after > 0 {
        notes.push(format!("{after} email{} come after the last chapter (it ends on {}). Ask the assistant to go on with the narrative.", if after == 1 { " has" } else { "s have" }, esc(&day(s(cv, "through")))));
    }
    if written && outside - after > 0 {
        notes.push(format!("{} email{} sent on days no chapter tells of.", outside - after, if outside - after == 1 { " was" } else { "s were" }));
    }
    let lacking = |v: &Value| -> String {
        let (untranslated, all) = (n(v, "untranslated"), list(v, "chapters").len() as i64);
        if untranslated <= 0 {
            return String::new();
        }
        let which = if untranslated == all { "The narrative is".to_string() } else { format!("{untranslated} of its {all} chapters are") };
        format!("<div class=\"note\">{which} not in {} yet. <a class=\"ask\" data-translate=\"{}\">Ask the assistant to translate</a></div>", named(&v["language"]), tag(v))
    };
    let switcher = if shown.len() > 1 {
        let buttons: String = shown.iter().map(|v| format!("<button data-set=\"{}\">{}</button>", tag(v), esc(&own_name_of(&lang(v).unwrap_or_default()).map(str::to_string).unwrap_or_else(|| lang(v).unwrap_or_default())))).collect();
        format!("<div id=\"lang\">{buttons}</div>")
    } else {
        String::new()
    };
    let emails = n(cv, "emails");
    let body = if written {
        let heads = shown
            .iter()
            .map(|v| {
                let title = v.get("title").and_then(Value::as_str).unwrap_or(node.data.title());
                let lead = if yes(v, "summary") { format!("<p class=\"lead\">{}</p>", esc(s(v, "summary"))) } else { String::new() };
                format!("<div data-l=\"{}\"><h1>{}</h1>{lead}{}</div>", tag(v), esc(title), lacking(v))
            })
            .collect::<Vec<_>>()
            .join("\n");
        let exported = if web.is_some() { format!(" · exported {} · links open the emails in Outlook on the web", esc(&day(now))) } else { String::new() };
        format!(
            "<nav><h2>Chapters</h2>{nav}</nav><div id=\"grip\" title=\"Drag to make the list of chapters wider or narrower; double-click to close it\"></div><button id=\"fold\"></button>\n<main>{}{switcher}<div class=\"col\">{heads}\n<div class=\"stats\">{} chapter{} · {} of {emails} emails cited · last written {}{exported}</div>\n{}\n{}</div></main>",
            if web.is_some() { "<button id=\"theme\"></button>" } else { "" },
            chapters.len(),
            plural(chapters.len() as i64),
            n(cv, "cited"),
            esc(&day(s(view, "saved"))),
            notes.iter().map(|note| format!("<div class=\"note\">{note}</div>")).collect::<Vec<_>>().join("\n"),
            sections.join("\n")
        )
    } else {
        let has = if emails > 0 { format!("It has {emails} saved email{} to tell it from. Ask the assistant to write it.", plural(emails)) } else { "It has no saved emails to tell it from yet.".to_string() };
        format!("<main><div class=\"empty\"><b>No project narrative written yet</b>The narrative of this node is its history told from its emails and documents, from the first to the last, with links to each. {has}</div></main>")
    };
    let hide = shown.iter().map(|v| format!("body:not([data-lang=\"{0}\"]) [data-l=\"{0}\"]{{display:none!important}}", tag(v))).collect::<Vec<_>>().join("\n");
    let first_shown = match language.filter(|l| !l.is_empty() && shown.iter().any(|v| lang(v).as_deref() == Some(*l))) {
        Some(language) => language.to_string(),
        None => lang(view).unwrap_or_default(),
    };
    let html = format!(
        "<!doctype html>\n<html lang=\"en\"><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width,initial-scale=1\">\n<title>Project Narrative</title>\n<style>{CSS}\n{hide}</style></head><body data-lang=\"{}\">\n{body}\n<div id=\"menu\"></div>\n<script>{SCRIPT}</script></body></html>\n",
        esc(&first_shown)
    );
    let references: Vec<Value> = shown.iter().flat_map(|v| list(v, "chapters").iter().flat_map(|c| list(c, "references").iter())).filter(|r| !yes(r, "missing")).cloned().collect();
    let once = |all: Vec<&str>| -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for item in all {
            if !out.iter().any(|o| o == item) {
                out.push(item.to_string());
            }
        }
        out
    };
    let texts = |key: &str| -> Vec<&str> { references.iter().filter_map(|r| r.get(key).and_then(Value::as_str)).collect() };
    let mut untranslated = Object::new();
    for v in shown.iter().filter(|v| v.get("language") != v.get("original")) {
        untranslated.insert(lang(v).unwrap_or_default(), v["untranslated"].clone());
    }
    let mut asked = texts("email");
    asked.extend(chapters.iter().flat_map(|c| list(c, "uncited").iter().map(|u| s(u, "key"))));
    let mut said = Object::new();
    said.insert("written".into(), json!(written));
    said.insert("saved".into(), view["saved"].clone());
    // The language it was written in, those it has text in, and how many chapters each other one lacks.
    said.insert("original".into(), view["original"].clone());
    said.insert("languages".into(), view["languages"].clone());
    said.insert("untranslated".into(), Value::Object(untranslated));
    said.insert(
        "chapters".into(),
        chapters
            .iter()
            .map(|c| {
                let mut row = Object::new();
                for key in ["id", "title", "from", "to"] {
                    if let Some(value) = c.get(key) {
                        row.insert(key.to_string(), value.clone());
                    }
                }
                Value::Object(row)
            })
            .collect(),
    );
    said.insert("coverage".into(), cv.clone());
    // What the page may ask for: only these.
    said.insert("emails".into(), json!(once(asked)));
    said.insert("files".into(), json!(once(texts("file"))));
    said.insert("versions".into(), json!(once(texts("version"))));
    Made { html, said, references }
}

/// Writes the page and says what it may ask the app for. `views` is the story in each of its languages (the
/// original first or not: each says which it is); the page holds them all and shows one, by the reader's choice.
pub fn story_page(tool_dir: &str, node: &TreeNode, views: &[Value]) -> Result<Value> {
    let dir = join_all(tool_dir, &["stories", node.data.id()]);
    private_dir(&dir)?;
    let made = render(node, views, None, None, "");
    let file = join(&dir, "index.html");
    private_file(&file, made.html.as_bytes())?;
    let mut out = Object::new();
    out.insert("node".into(), json!(node.path));
    out.insert("file".into(), json!(file));
    out.extend(made.said);
    Ok(Value::Object(out))
}

/// Writes the story as one file to carry away (`story export`): the same page, on its own, in which a reference
/// opens its email in Outlook on the web (`links`: the address of each email, by key) instead of asking the app.
/// Files are not in it: a reference to an attachment or a version opens the email it came with. `now` is the
/// moment of the export, as the clock writes it.
pub fn story_export(node: &TreeNode, views: &[Value], links: &HashMap<String, String>, file: &str, language: Option<&str>, now: &str) -> Result<Value> {
    let made = render(node, views, Some(links), language, now);
    private_file(file, made.html.as_bytes())?;
    let mut cited: Vec<&str> = Vec::new();
    for email in made.references.iter().filter_map(|r| r.get("email").and_then(Value::as_str)) {
        if !cited.contains(&email) {
            cited.push(email);
        }
    }
    Ok(json!({
        "node": node.path,
        "file": file,
        "written": made.said["written"],
        "language": language.map(|l| json!(l)).unwrap_or_else(|| made.said["original"].clone()),
        "chapters": made.said["chapters"].as_array().map_or(0, Vec::len),
        // The emails the story points to: how many open in Outlook on the web, and how many have no address there.
        "linked": cited.iter().filter(|k| links.contains_key(**k)).count(),
        "unlinked": cited.iter().filter(|k| !links.contains_key(**k)).count(),
    }))
}

/// For the rule test: a chapter's text as the page writes it.
pub fn html_of(text: &str, references: &[Value]) -> String {
    Writer { web: None, trail: None }.story_html(text, references)
}
