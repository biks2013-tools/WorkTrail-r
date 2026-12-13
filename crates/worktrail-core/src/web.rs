//! Port of src/web.ts: the web for the assistant (upstream's decision of 2026-12-10, P-233). `web search` asks a
//! search service (Tavily, `TAVILY_API_KEY`) and `web read` fetches one page itself, with no service in between,
//! and gives its text. Both only read, and neither keeps anything in the tree.
//!
//! What goes out is the query or the address, and nothing else: no cookies, no name of this tool or of the user.
//! `web read` goes only to public addresses over http(s): an address of this machine or of a private network
//! (also behind a name, also after a redirect) is refused. The check is here, between resolving a name and
//! connecting: the port is given only addresses that passed it. What comes back is text from outside, never
//! trusted.

use crate::brand;
use crate::config::Config;
use crate::errors::{Error, Result};
use crate::page_text::{page_text_cache, page_texts};
use crate::paths::join;
use crate::ports::Pdf;
use crate::text::{JS_S, js_re, js_trim, utf16_len, utf16_slice};
use crate::web_port::{Fetched, Get, Post, Web, WebFailure};
use serde_json::{Value, json};
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
use std::time::{Duration, Instant};
use url::{Host, Url};
use worktrail_contract::Object;

const SEARCH_URL: &str = "https://api.tavily.com/search";
pub const SEARCH_KEY: &str = "TAVILY_API_KEY";
/// Tavily's own limit for a query.
const QUERY_LIMIT: usize = 400;
const SEARCH_TIMEOUT_MS: u64 = 30_000;
const READ_TIMEOUT_MS: u64 = 25_000;
/// The bytes of a page read, after unpacking; what is past them is left out and said (`cut`).
const PAGE_BYTES: usize = 5_000_000;
/// The characters of text given back.
const TEXT_LIMIT: usize = 400_000;
const REDIRECTS: usize = 5;
/// What a browser would say it is, without a name: the tool and the user are not told to the sites read.
const AGENT: &str = "Mozilla/5.0 (compatible; page-reader)";

const TOPICS: [&str; 3] = ["general", "news", "finance"];
const SINCE: [&str; 4] = ["day", "week", "month", "year"];

fn web(message: impl Into<String>) -> Error {
    Error::new("web", message)
}

/// For the tests only, which never reach the network: an address of this machine that stands for the search
/// service (`WORKTRAIL_TEST_TAVILY_URL`) or that `web read` may go to (`WORKTRAIL_TEST_WEB_URL`). Only
/// http://127.0.0.1:<port> is accepted; anything else is an error, never ignored. It is taken from the shell's
/// environment alone, as upstream takes it, never from a settings file. Do not widen this.
fn test_address(config: &Config, name: &str) -> Result<Option<Url>> {
    let name = brand::env(name);
    let Some(value) = config.shell(&name).filter(|v| !v.is_empty()) else { return Ok(None) };
    let wrong = || Error::config(format!("{name} is only for tests and must be an address of this machine (http://127.0.0.1:<port>); it is '{value}'."));
    if !js_re!(r"^http://127\.0\.0\.1:[0-9]+(/[A-Za-z0-9._/-]*)?$").is_match(value) {
        return Err(wrong());
    }
    Url::parse(value).map(Some).map_err(|_| wrong())
}

// Search

#[derive(Default)]
pub struct SearchOptions<'a> {
    /// As JavaScript's `Number` reads what was given.
    pub top: Option<f64>,
    pub topic: Option<&'a str>,
    pub since: Option<&'a str>,
    pub sites: &'a [String],
}

pub fn web_search(config: &Config, port: &dyn Web, query: &str, options: &SearchOptions) -> Result<Value> {
    let asked = js_trim(query);
    if asked.is_empty() {
        return Err(Error::usage("Say what to search for."));
    }
    if utf16_len(asked) > QUERY_LIMIT {
        return Err(Error::usage(format!("The search is {} characters long; the limit is {QUERY_LIMIT}.", utf16_len(asked))));
    }
    let top = options.top.unwrap_or(8.0);
    if !(top.is_finite() && top.fract() == 0.0 && (1.0..=20.0).contains(&top)) {
        return Err(Error::usage("--top is a number from 1 to 20."));
    }
    if options.topic.is_some_and(|t| !TOPICS.contains(&t)) {
        return Err(Error::usage(format!("--topic is one of: {}.", TOPICS.join(", "))));
    }
    if options.since.is_some_and(|s| !SINCE.contains(&s)) {
        return Err(Error::usage(format!("--since is one of: {}.", SINCE.join(", "))));
    }
    let sites: Vec<String> = options.sites.iter().map(|s| js_trim(s).to_lowercase()).collect();
    if let Some(bad) = sites.iter().find(|s| !js_re!(r"^[a-z0-9]([a-z0-9-]*[a-z0-9])?(\.[a-z0-9]([a-z0-9-]*[a-z0-9])?)+$").is_match(s)) {
        return Err(Error::usage(format!("--site is a domain like example.com; \"{bad}\" is not one.")));
    }

    let endpoint = test_address(config, "TEST_TAVILY_URL")?.map(String::from).unwrap_or_else(|| SEARCH_URL.to_string());
    let token = config.need(SEARCH_KEY, "the key of the Tavily search service, from tavily.com")?;
    let mut body = Object::new();
    body.insert("query".into(), json!(asked));
    body.insert("max_results".into(), json!(top as u64));
    if let Some(topic) = options.topic {
        body.insert("topic".into(), json!(topic));
    }
    if let Some(since) = options.since {
        body.insert("time_range".into(), json!(since));
    }
    if !sites.is_empty() {
        body.insert("include_domains".into(), json!(sites));
    }
    let authorization = format!("Bearer {token}");
    let post = Post { url: &endpoint, headers: &[("Authorization", &authorization), ("Content-Type", "application/json")], body: &Value::Object(body).to_string(), timeout_ms: SEARCH_TIMEOUT_MS };
    // Upstream's `fetch` says "fetch failed" for every failure that is not the time running out, a redirect
    // (which it is told to take as an error) among them.
    let failed = |why: String| web(format!("The search service did not answer: {why}."));
    let (status, bytes) = match port.post(&post) {
        Ok((status, _)) if (300..400).contains(&status) && ![304, 305, 306].contains(&status) => return Err(failed("fetch failed".to_string())),
        Ok(answer) => answer,
        Err(WebFailure::TimedOut) => return Err(failed(format!("no answer in {} seconds", SEARCH_TIMEOUT_MS / 1000))),
        Err(_) => return Err(failed("fetch failed".to_string())),
    };
    let answer: Value = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
    if !(200..300).contains(&status) {
        let said = answer.get("detail").and_then(|d| d.as_object()).and_then(|d| d.get("error")).and_then(Value::as_str).unwrap_or("");
        let said = if said.is_empty() { String::new() } else { format!(": {said}") };
        if status == 401 {
            return Err(Error::config(format!("The search service refused the key in {SEARCH_KEY}. Set a valid one with: {} config set {SEARCH_KEY} <value>", brand::EXECUTABLE)));
        }
        if [429, 432, 433].contains(&status) {
            return Err(web(format!("The search service's limit is reached ({status}){said}.")));
        }
        return Err(web(format!("The search service answered {status}{said}.")));
    }
    let Some(results) = answer.get("results").and_then(Value::as_array) else {
        return Err(web("The search service's answer has no results in it."));
    };
    let text = |r: &Value, key: &str| r.get(key).and_then(Value::as_str).unwrap_or("").to_string();
    let rows: Vec<Value> = results
        .iter()
        .filter(|r| js_re!(r"^(?i-u:https?)://").is_match(&text(r, "url")))
        .map(|r| {
            let mut row = Object::new();
            row.insert("title".into(), json!(utf16_slice(&text(r, "title"), 0, 300)));
            row.insert("url".into(), json!(text(r, "url")));
            row.insert("snippet".into(), json!(utf16_slice(&text(r, "content"), 0, 2000)));
            let date = text(r, "published_date");
            if !date.is_empty() {
                row.insert("date".into(), json!(date));
            }
            Value::Object(row)
        })
        .collect();
    Ok(json!({ "query": asked, "service": "tavily", "results": rows }))
}

// Reading a page

const PRIVATE_4: [(&str, u32); 14] = [
    ("0.0.0.0", 8), ("10.0.0.0", 8), ("100.64.0.0", 10), ("127.0.0.0", 8), ("169.254.0.0", 16), ("172.16.0.0", 12), ("192.0.0.0", 24), ("192.0.2.0", 24),
    ("192.168.0.0", 16), ("198.18.0.0", 15), ("198.51.100.0", 24), ("203.0.113.0", 24), ("224.0.0.0", 4), ("240.0.0.0", 4),
];
const PRIVATE_6: [(&str, u32); 10] =
    [("::", 128), ("::1", 128), ("64:ff9b::", 96), ("64:ff9b:1::", 48), ("100::", 64), ("2001:db8::", 32), ("2002::", 16), ("fc00::", 7), ("fe80::", 10), ("ff00::", 8)];

fn public_4(address: Ipv4Addr) -> bool {
    let bits = u32::from(address);
    !PRIVATE_4.iter().any(|(net, size)| {
        let net = u32::from(net.parse::<Ipv4Addr>().expect("a written address"));
        (bits ^ net) >> (32 - size) == 0
    })
}

/// Whether an address is one of the public network: not this machine, a private network, a link or a group.
pub fn public_ip(address: IpAddr) -> bool {
    match address {
        IpAddr::V4(v4) => public_4(v4),
        IpAddr::V6(v6) => {
            // An IPv4 address written as IPv6 is judged as the IPv4 address it is.
            if let Some(v4) = v6.to_ipv4_mapped() {
                return public_4(v4);
            }
            let bits = u128::from(v6);
            !PRIVATE_6.iter().any(|(net, size)| {
                let net = u128::from(net.parse::<Ipv6Addr>().expect("a written address"));
                (bits ^ net) >> (128 - size) == 0
            })
        }
    }
}

/// The same, for an address as text; what is no address is not public.
pub fn public_address(address: &str) -> bool {
    address.parse::<IpAddr>().is_ok_and(public_ip)
}

/// The address as it may be asked for: http or https, a host, no name and password in it.
fn checked(given: &str, base: Option<&Url>) -> Result<Url> {
    let parsed = match base {
        Some(base) => base.join(given),
        None => Url::parse(given),
    };
    let Ok(mut url) = parsed else {
        return Err(Error::usage(format!("\"{}\" is not an address of the web.", utf16_slice(given, 0, 200))));
    };
    if url.scheme() != "http" && url.scheme() != "https" {
        return Err(web(format!("Only http and https addresses are read; \"{}://…\" is not.", url.scheme())));
    }
    if !url.username().is_empty() || url.password().is_some_and(|p| !p.is_empty()) {
        return Err(web("An address with a name or a password in it is not read."));
    }
    if url.host_str().unwrap_or("").is_empty() {
        return Err(Error::usage(format!("\"{}\" names no site.", utf16_slice(given, 0, 200))));
    }
    url.set_fragment(None);
    Ok(url)
}

/// An address as JavaScript's `new URL(given, base)` reads it: protocol, username, password, hostname, port,
/// pathname, and the whole of it without what follows "#". None where `new URL` throws. For the vectors.
pub fn url_parts(given: &str, base: Option<&str>) -> Option<[String; 7]> {
    let mut url = match base {
        Some(base) => Url::parse(base).ok()?.join(given).ok()?,
        None => Url::parse(given).ok()?,
    };
    let parts = [format!("{}:", url.scheme()), url.username().to_string(), url.password().unwrap_or("").to_string(), url.host_str().unwrap_or("").to_string(), url.port().map(|p| p.to_string()).unwrap_or_default(), url.path().to_string()];
    url.set_fragment(None);
    let [a, b, c, d, e, f] = parts;
    Some([a, b, c, d, e, f, url.to_string()])
}

fn timed_out() -> Error {
    web(format!("The page did not answer in {} seconds.", READ_TIMEOUT_MS / 1000))
}

/// One request, to addresses checked before the connection is asked for.
fn get(port: &dyn Web, url: &Url, local: Option<&Url>, deadline: Instant) -> Result<Fetched> {
    let hostname = url.host_str().unwrap_or("");
    // The one address the tests may reach; everything else of this machine stays refused.
    let allowed = local.is_some_and(|local| url.scheme() == "http" && url.host() == Some(Host::Ipv4(Ipv4Addr::LOCALHOST)) && url.port() == local.port());
    let refuse = |address: IpAddr| web(format!("\"{hostname}\" is at {address}, an address of this machine or of a private network: it is not read."));
    let literal = match url.host() {
        Some(Host::Ipv4(address)) => Some(IpAddr::V4(address)),
        Some(Host::Ipv6(address)) => Some(IpAddr::V6(address)),
        _ => None,
    };
    if let Some(address) = literal.filter(|a| !allowed && !public_ip(*a)) {
        return Err(refuse(address));
    }
    if deadline <= Instant::now() {
        return Err(timed_out());
    }
    let addresses = match literal {
        Some(address) => vec![address],
        None => {
            // Every address the name stands for is checked here, before any connection: a name that points at
            // this machine is refused, and the port connects to nothing but what passed.
            let found = port.resolve(hostname).map_err(|why| web(format!("The page could not be reached: {why}.")))?;
            if let Some(bad) = found.iter().find(|a| !public_ip(**a)) {
                return Err(refuse(*bad));
            }
            if found.is_empty() {
                return Err(web(format!("The page could not be reached: \"{hostname}\" has no address.")));
            }
            found
        }
    };
    let left = deadline.saturating_duration_since(Instant::now());
    if left.is_zero() {
        return Err(timed_out());
    }
    let headers = [("User-Agent", AGENT), ("Accept", "text/html,application/xhtml+xml,text/plain,application/pdf;q=0.9,*/*;q=0.5"), ("Accept-Encoding", "gzip, deflate, br"), ("Accept-Language", "en,*;q=0.5")];
    port.get(&Get { url: url.as_str(), addresses: &addresses, headers: &headers, limit: PAGE_BYTES, timeout_ms: left.as_millis().max(1) as u64 }).map_err(|failure| match failure {
        WebFailure::TimedOut => timed_out(),
        WebFailure::Unreached(why) => web(format!("The page could not be reached: {why}.")),
        WebFailure::Broken(why) => web(format!("The page could not be read: {why}.")),
    })
}

const ENTITIES: [(&str, &str); 26] = [
    ("amp", "&"), ("lt", "<"), ("gt", ">"), ("quot", "\""), ("apos", "'"), ("nbsp", " "), ("ndash", "–"), ("mdash", "—"), ("hellip", "…"), ("laquo", "«"), ("raquo", "»"), ("lsquo", "‘"), ("rsquo", "’"),
    ("ldquo", "“"), ("rdquo", "”"), ("copy", "©"), ("reg", "®"), ("trade", "™"), ("euro", "€"), ("pound", "£"), ("deg", "°"), ("middot", "·"), ("bull", "•"), ("times", "×"), ("rarr", "→"), ("larr", "←"),
];

fn decode(text: &str) -> String {
    js_re!(r"&(#[xX][0-9a-fA-F]+|#[0-9]+|[a-zA-Z][a-zA-Z0-9]*);")
        .replace_all(text, |m: &regex::Captures| {
            let name = &m[1];
            if let Some(number) = name.strip_prefix('#') {
                let code = match number.strip_prefix(['x', 'X']) {
                    Some(hex) => u32::from_str_radix(hex, 16).ok(),
                    None => number.parse::<u32>().ok(),
                };
                return match code.filter(|c| *c > 0 && *c <= 0x10ffff) {
                    // Half of a pair, which is no character by itself, is given as the mark for one.
                    Some(code) => char::from_u32(code).unwrap_or('\u{fffd}').to_string(),
                    None => m[0].to_string(),
                };
            }
            let lowered = name.to_ascii_lowercase();
            ENTITIES.iter().find(|(n, _)| *n == lowered).map(|(_, c)| c.to_string()).unwrap_or_else(|| m[0].to_string())
        })
        .into_owned()
}

fn plain(part: &str) -> String {
    let bare = js_re!(r"<[^>]*>").replace_all(part, " ");
    js_trim(&js_re!(r"{S}+").replace_all(&decode(&bare), " ")).to_string()
}

/// Upstream's `<(script|style|…)\b[\s\S]*?<\/\1\s*>` → " ": from the opening of one of these to the first closing
/// of the same one, whatever the capitals.
fn without_unshown(html: &str) -> String {
    let opening = js_re!(r"<(?i-u:(script|style|noscript|svg|template|head|title|iframe|object|select|canvas))(?-u:\b)");
    let mut out = String::with_capacity(html.len());
    let mut at = 0;
    while let Some(m) = opening.captures_at(html, at) {
        let whole = m.get(0).expect("the match");
        let name = m[1].to_ascii_lowercase();
        let closing = regex::Regex::new(&format!(r"</(?i-u:{name}){JS_S}*>")).expect("a tag's name");
        match closing.find_at(html, whole.end()) {
            Some(end) => {
                out.push_str(&html[at..whole.start()]);
                out.push(' ');
                at = end.end();
            }
            // Never closed: it stays, and the look goes on after its "<".
            None => {
                out.push_str(&html[at..whole.start() + 1]);
                at = whole.start() + 1;
            }
        }
    }
    out.push_str(&html[at..]);
    out
}

pub struct PageText {
    pub title: String,
    pub text: String,
}

/// The text of an HTML page: its title, headings as "# …", list items as "- …", links as [text](address).
pub fn html_text(html: &str, base: &str) -> PageText {
    let title = js_re!(r"(?s)<(?i-u:title)(?-u:\b)[^>]*>(.*?)</(?i-u:title)>").captures(html).map(|m| plain(&m[1])).unwrap_or_default();
    let title = utf16_slice(&title, 0, 300);
    let base = Url::parse(base).ok();
    let text = js_re!(r"(?s)<!--.*?-->").replace_all(html, " ");
    let text = without_unshown(&text);
    let text = js_re!(r#"(?s)<(?i-u:a)(?-u:\b)[^>]*?(?-u:\b)(?i-u:href){S}*={S}*(?:"([^"]*)"|'([^']*)'|([^{S}>]+))[^>]*>(.*?)</(?i-u:a){S}*>"#).replace_all(&text, |m: &regex::Captures| {
        let label = plain(m.get(4).map_or("", |g| g.as_str()));
        let href = decode(js_trim(m.get(1).or(m.get(2)).or(m.get(3)).map_or("", |g| g.as_str())));
        if label.is_empty() {
            return " ".to_string();
        }
        if href.is_empty() || href.starts_with('#') || js_re!(r"^(?i-u:javascript|mailto|tel|data):").is_match(&href) {
            return label;
        }
        // `new URL(href, base)`: a base that is no address makes every link plain text.
        match base.as_ref().map(|base| base.join(&href)) {
            Some(Ok(to)) if to.scheme() == "http" || to.scheme() == "https" => format!("[{label}]({to})"),
            _ => label,
        }
    });
    let text = js_re!(r"<(?i-u:br)(?-u:\b)[^>]*>").replace_all(&text, "\n");
    let text = js_re!(r"<(?i-u:h)([1-6])(?-u:\b)[^>]*>").replace_all(&text, |m: &regex::Captures| format!("\n\n{} ", "#".repeat(m[1].parse().unwrap_or(1))));
    let text = js_re!(r"<(?i-u:li)(?-u:\b)[^>]*>").replace_all(&text, "\n- ");
    let text = js_re!(r"</(?i-u:td|th){S}*>").replace_all(&text, " | ");
    let text = js_re!(r"</?(?i-u:p|div|section|article|header|footer|main|aside|nav|ul|ol|table|tr|blockquote|pre|h[1-6]|figure|figcaption|form|dl|dt|dd|hr)(?-u:\b)[^>]*>").replace_all(&text, "\n");
    let text = js_re!(r"<[^>]*>").replace_all(&text, " ");
    let lines: Vec<String> = decode(&text).split('\n').map(|line| js_trim(&js_re!(r"[ \t\r\x0C\x0B\u{a0}]+").replace_all(line, " ")).to_string()).collect();
    let text = js_re!(r"\n{3,}").replace_all(&lines.join("\n"), "\n\n").into_owned();
    PageText { title, text: js_trim(&text).to_string() }
}

/// The text a label names the encoding of, as `new TextDecoder(label).decode(bytes)`: a label that is unknown
/// (or one that only stands for "not to be read") gives UTF-8.
pub fn text_of(body: &[u8], label: Option<&str>) -> String {
    let encoding = label.and_then(|label| encoding_rs::Encoding::for_label_no_replacement(label.as_bytes())).unwrap_or(encoding_rs::UTF_8);
    encoding.decode_with_bom_removal(body).0.into_owned()
}

fn decoded(body: &[u8], kind: &str) -> String {
    let named = js_re!(r#"(?i-u:charset){S}*={S}*"?([A-Za-z0-9._-]+)"#).captures(kind).map(|m| m[1].to_string()).or_else(|| {
        let head: String = body.iter().take(4096).map(|b| char::from(*b)).collect();
        js_re!(r#"<(?i-u:meta)(?-u:\b)[^>]*(?i-u:charset){S}*={S}*["']?([A-Za-z0-9._-]+)"#).captures(&head).map(|m| m[1].to_string())
    });
    text_of(body, named.as_deref())
}

/// Removes a file when it goes out of use, whatever happened in between.
struct Removed(Vec<String>);

impl Drop for Removed {
    fn drop(&mut self) {
        for file in &self.0 {
            let _ = std::fs::remove_file(file);
        }
    }
}

/// Reads one page of the web: its text, with where it was found in the end (after redirects).
pub fn web_read(config: &Config, port: &dyn Web, pdf: &dyn Pdf, given: &str) -> Result<Value> {
    let local = test_address(config, "TEST_WEB_URL")?;
    let deadline = Instant::now() + Duration::from_millis(READ_TIMEOUT_MS);
    let asked = js_trim(given);
    let mut url = checked(asked, None)?;
    let mut fetched = None;
    for hop in 0..=REDIRECTS {
        let answer = get(port, &url, local.as_ref(), deadline)?;
        let to = answer.header("location").filter(|to| !to.is_empty()).map(str::to_string);
        let Some(to) = to.filter(|_| (300..400).contains(&answer.status)) else {
            fetched = Some(answer);
            break;
        };
        if hop == REDIRECTS {
            return Err(web(format!("The address was sent on more than {REDIRECTS} times.")));
        }
        url = checked(&to, Some(&url))?;
    }
    let Some(fetched) = fetched else { return Err(web("The page gave no answer.")) };
    if !(200..300).contains(&fetched.status) {
        return Err(web(format!("The site answered {} for {url}.", fetched.status)));
    }

    let kind_whole = fetched.header("content-type").unwrap_or("").to_lowercase();
    let kind = js_trim(kind_whole.split(';').next().unwrap_or("")).to_string();
    let mut title = String::new();
    let text;
    if kind == "application/pdf" || (kind == "application/octet-stream" && url.path().to_lowercase().ends_with(".pdf")) {
        if fetched.cut {
            return Err(web(format!("The PDF at {url} is larger than {} MB and was not read.", PAGE_BYTES / 1_000_000)));
        }
        // The pages' text, by the reader the documents use; the file is not kept.
        let dir = join(&config.tool_dir, "web");
        crate::render::private_dir(&dir)?;
        let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis());
        let file = join(&dir, &format!("page-{}-{stamp}.pdf", std::process::id()));
        let mut kept = Removed(vec![file.clone()]);
        crate::settings::private_file(&file, &fetched.body)?;
        kept.0.push(page_text_cache(&config.tool_dir, &file)?);
        let pages = page_texts(pdf, &config.tool_dir, std::slice::from_ref(&file))?.remove(&file).flatten();
        let Some(pages) = pages else { return Err(web(format!("The PDF at {url} could not be read."))) };
        text = pages.iter().enumerate().map(|(i, page)| format!("--- page {} ---\n{}", i + 1, js_trim(page))).collect::<Vec<_>>().join("\n\n");
    } else if kind == "text/html" || kind == "application/xhtml+xml" || kind.is_empty() {
        let page = html_text(&decoded(&fetched.body, &kind_whole), url.as_str());
        title = page.title;
        text = page.text;
    } else if kind.starts_with("text/") || js_re!(r"^application/([a-z0-9.+-]*\+)?(json|xml)$").is_match(&kind) {
        text = js_trim(&decoded(&fetched.body, &kind_whole)).to_string();
    } else {
        return Err(web(format!("{url} is a file of the kind \"{kind}\", not a page with text: it was not read.")));
    }
    let characters = utf16_len(&text);
    Ok(json!({
        "url": url.as_str(),
        "asked": if asked == url.as_str() { Value::Null } else { json!(asked) },
        "title": title,
        "type": if kind.is_empty() { "text/html" } else { kind.as_str() },
        "characters": characters,
        "cut": fetched.cut || characters > TEXT_LIMIT,
        "text": utf16_slice(&text, 0, TEXT_LIMIT),
    }))
}
