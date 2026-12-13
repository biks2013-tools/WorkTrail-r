//! The rules of the web commands, with the way to the web replaced by a fake that records what it is asked:
//!
//! - `web read` connects only to public addresses: an address of this machine or of a private network is refused
//!   by number, behind a name (every address the name stands for is checked) and after a redirect, and nothing
//!   is fetched when the check fails. The port is given exactly the addresses that passed.
//! - Only http and https, no name or password in the address, at most five redirects.
//! - The test addresses open one address of this machine, only from the shell's environment, only as
//!   http://127.0.0.1:<port>; anything else is an error.
//! - `web search` sends the query and the options and nothing else; the key goes in one header and never comes
//!   back in an answer or an error; without a key nothing is sent.
//! - Nothing of a page read is kept in the tool's folder.

use std::net::IpAddr;
use std::path::PathBuf;
use std::sync::Mutex;
use worktrail_core::config::{Config, ConfigInputs, Flags};
use worktrail_core::ops::{Context, web};
use worktrail_core::web_port::{Fetched, Get, Post, Web, WebFailure};

/// A POST: the address, the headers and the body.
type Posted = (String, Vec<(String, String)>, String);

/// A small web: names with their addresses, and pages by address.
#[derive(Default)]
struct Net {
    resolved: Mutex<Vec<String>>,
    /// Every GET: the address asked for and the addresses the connection was allowed to.
    fetched: Mutex<Vec<(String, Vec<IpAddr>)>>,
    headers: Mutex<Vec<Vec<(String, String)>>>,
    posted: Mutex<Vec<Posted>>,
}

fn ip(text: &str) -> IpAddr {
    text.parse().unwrap()
}

fn page(status: u16, headers: &[(&str, &str)], body: &str) -> Result<Fetched, WebFailure> {
    Ok(Fetched { status, headers: headers.iter().map(|(n, v)| (n.to_string(), v.to_string())).collect(), body: body.as_bytes().to_vec(), cut: false })
}

impl Web for Net {
    fn resolve(&self, name: &str) -> Result<Vec<IpAddr>, String> {
        self.resolved.lock().unwrap().push(name.to_string());
        match name {
            "public.example" | "hops.example" | "loop.example" => Ok(vec![ip("93.184.216.34"), ip("2606:2800:220:1::1")]),
            "inside.example" => Ok(vec![ip("10.0.0.7")]),
            "mixed.example" => Ok(vec![ip("93.184.216.34"), ip("192.168.1.9")]),
            "mapped.example" => Ok(vec![ip("::ffff:127.0.0.1")]),
            "localhost" => Ok(vec![ip("::1"), ip("127.0.0.1")]),
            "nothing.example" => Ok(Vec::new()),
            _ => Err(format!("no such name: {name}")),
        }
    }

    fn get(&self, get: &Get) -> Result<Fetched, WebFailure> {
        self.fetched.lock().unwrap().push((get.url.to_string(), get.addresses.to_vec()));
        self.headers.lock().unwrap().push(get.headers.iter().map(|(n, v)| (n.to_string(), v.to_string())).collect());
        assert_eq!(get.limit, 5_000_000);
        assert!(get.timeout_ms > 0 && get.timeout_ms <= 25_000);
        match get.url {
            "http://public.example/page" | "http://127.0.0.1:8123/page" => page(200, &[("content-type", "text/html; charset=utf-8")], "<title>T</title><p>Text <a href=\"/more\">more</a></p><script>no()</script>"),
            "http://public.example/to-number" => page(302, &[("location", "http://10.0.0.1/admin")], ""),
            "http://public.example/to-name" => page(301, &[("location", "//inside.example/x")], ""),
            "http://public.example/to-metadata" => page(307, &[("location", "http://169.254.169.254/latest/meta-data/")], ""),
            "http://public.example/to-file" => page(302, &[("location", "file:///etc/passwd")], ""),
            "http://public.example/to-local" => page(302, &[("location", "http://localhost:8123/page")], ""),
            "http://public.example/to-page" => page(302, &[("location", "/page#part")], ""),
            "http://public.example/picture" => page(200, &[("content-type", "image/png")], "PNG"),
            "http://public.example/gone" => page(404, &[], "no"),
            "http://public.example/slow" => Err(WebFailure::TimedOut),
            url if url.starts_with("http://loop.example/") => page(302, &[("location", "/again")], ""),
            other => panic!("asked for {other}"),
        }
    }

    fn post(&self, post: &Post) -> Result<(u16, Vec<u8>), WebFailure> {
        self.posted.lock().unwrap().push((post.url.to_string(), post.headers.iter().map(|(n, v)| (n.to_string(), v.to_string())).collect(), post.body.to_string()));
        assert_eq!(post.timeout_ms, 30_000);
        let key = post.headers.iter().find(|(n, _)| *n == "Authorization").map(|(_, v)| *v).unwrap_or("");
        match key {
            "Bearer good-key" => Ok((200, br#"{"results":[{"title":"One","url":"https://example.com/1","content":"Snippet","published_date":"2026-12-01"},{"title":"Not the web","url":"ftp://example.com/2","content":"x"}]}"#.to_vec())),
            "Bearer moved-key" => Ok((302, Vec::new())),
            _ => Ok((401, br#"{"detail":{"error":"Unauthorized"}}"#.to_vec())),
        }
    }
}

struct Setup {
    home: PathBuf,
    cwd: PathBuf,
}

impl Setup {
    fn new(name: &str) -> Setup {
        let base = std::env::temp_dir().join(format!("worktrail-web-rules-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let (home, cwd) = (base.join("home"), base.join("cwd"));
        std::fs::create_dir_all(&home).unwrap();
        std::fs::create_dir_all(&cwd).unwrap();
        Setup { home, cwd }
    }

    fn config(&self, env: &[(&str, &str)]) -> Config {
        Config::new(ConfigInputs {
            env: env.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect(),
            home_dir: self.home.to_string_lossy().into_owned(),
            cwd: self.cwd.to_string_lossy().into_owned(),
            flags: Flags { root: None, meetings_dir: None, mail_command: None },
        })
        .unwrap()
    }

    fn tool_file(&self) -> PathBuf {
        self.home.join(".tool-agents").join("worktrail").join(".env")
    }
}

impl Drop for Setup {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(self.home.parent().unwrap());
    }
}

fn refused(config: &Config, net: &Net, url: &str) -> String {
    let error = web::read(&Context::system(config).with_web(net), url).expect_err(url);
    assert_eq!(error.kind, "web", "{url}: {}", error.message);
    error.message
}

const PRIVATE: &str = "this machine or of a private network";

#[test]
fn an_address_of_this_machine_or_of_a_private_network_is_refused_by_number_and_nothing_is_asked() {
    let s = Setup::new("number");
    let (config, net) = (s.config(&[]), Net::default());
    for url in [
        "http://127.0.0.1/", "http://127.0.0.1:8123/page", "http://10.0.0.1/", "http://192.168.1.1/admin", "http://169.254.169.254/latest/meta-data/", "http://172.16.5.5/", "http://100.64.0.1/", "http://0.0.0.0/",
        "http://[::1]/", "http://[::ffff:127.0.0.1]/", "http://[::ffff:7f00:1]/", "http://[fe80::1]/", "http://[fd00::1]/", "https://127.0.0.1/",
        // Other ways to write 127.0.0.1, which reading the address makes plain.
        "http://2130706433/", "http://0x7f.1/", "http://017700000001/", "http://127.1/",
    ] {
        assert!(refused(&config, &net, url).contains(PRIVATE), "{url}");
    }
    assert!(net.resolved.lock().unwrap().is_empty());
    assert!(net.fetched.lock().unwrap().is_empty());
}

#[test]
fn a_name_is_checked_by_every_address_it_stands_for_before_anything_is_fetched() {
    let s = Setup::new("name");
    let (config, net) = (s.config(&[]), Net::default());
    for url in ["http://inside.example/", "https://mixed.example/x", "http://mapped.example/", "http://localhost:8123/page", "http://LOCALHOST/"] {
        assert!(refused(&config, &net, url).contains(PRIVATE), "{url}");
    }
    assert!(refused(&config, &net, "http://unknown.example/").contains("could not be reached"));
    assert!(refused(&config, &net, "http://nothing.example/").contains("could not be reached"));
    assert_eq!(net.resolved.lock().unwrap().len(), 7);
    assert!(net.fetched.lock().unwrap().is_empty(), "nothing is fetched when the check fails");

    // A public name is fetched, and the connection is allowed to exactly the addresses that were checked.
    let read = web::read(&Context::system(&config).with_web(&net), " http://public.example/page ").unwrap();
    assert_eq!(read["url"], "http://public.example/page");
    assert_eq!(read["asked"], serde_json::Value::Null);
    assert_eq!(read["title"], "T");
    assert_eq!(read["text"], "Text [more](http://public.example/more)");
    assert_eq!(*net.fetched.lock().unwrap(), vec![("http://public.example/page".to_string(), vec![ip("93.184.216.34"), ip("2606:2800:220:1::1")])]);
    // What is sent with it names neither the tool nor the user, and holds no cookie and no key.
    let headers = net.headers.lock().unwrap()[0].clone();
    assert_eq!(headers.iter().map(|(n, _)| n.as_str()).collect::<Vec<_>>(), ["User-Agent", "Accept", "Accept-Encoding", "Accept-Language"]);
    assert!(!headers.iter().any(|(_, v)| v.to_lowercase().contains("worktrail") || v.to_lowercase().contains("worktree")));
}

#[test]
fn a_redirect_is_checked_like_the_first_address() {
    let s = Setup::new("redirect");
    let (config, net) = (s.config(&[]), Net::default());
    for path in ["to-number", "to-name", "to-metadata", "to-local"] {
        assert!(refused(&config, &net, &format!("http://public.example/{path}")).contains(PRIVATE), "{path}");
    }
    assert!(refused(&config, &net, "http://public.example/to-file").contains("Only http and https"));
    // Each of the five was fetched once, and nothing after it.
    let fetched: Vec<String> = net.fetched.lock().unwrap().iter().map(|(url, _)| url.clone()).collect();
    assert_eq!(fetched, ["to-number", "to-name", "to-metadata", "to-local", "to-file"].map(|p| format!("http://public.example/{p}")));

    // A redirect to a public page is followed, without what follows "#"; six in a row are not.
    let read = web::read(&Context::system(&config).with_web(&net), "http://public.example/to-page").unwrap();
    assert_eq!((read["url"].as_str(), read["asked"].as_str()), (Some("http://public.example/page"), Some("http://public.example/to-page")));
    let before = net.fetched.lock().unwrap().len();
    assert!(refused(&config, &net, "http://loop.example/start").contains("more than 5 times"));
    assert_eq!(net.fetched.lock().unwrap().len() - before, 6);
}

#[test]
fn only_pages_of_the_web_are_read() {
    let s = Setup::new("kinds");
    let (config, net) = (s.config(&[]), Net::default());
    assert!(refused(&config, &net, "file:///etc/passwd").contains("Only http and https"));
    assert!(refused(&config, &net, "ftp://public.example/x").contains("Only http and https"));
    assert!(refused(&config, &net, "http://user:pw@public.example/page").contains("name or a password"));
    assert!(refused(&config, &net, "http://user@public.example/page").contains("name or a password"));
    assert!(net.fetched.lock().unwrap().is_empty() && net.resolved.lock().unwrap().is_empty());
    assert_eq!(web::read(&Context::system(&config).with_web(&net), "not an address").unwrap_err().kind, "usage");
    assert!(refused(&config, &net, "http://public.example/picture").contains("image/png"));
    assert!(refused(&config, &net, "http://public.example/gone").contains("answered 404"));
    assert!(refused(&config, &net, "http://public.example/slow").contains("did not answer in 25 seconds"));
    // Nothing of what was read stays in the tool's folder.
    let tool = s.home.join(".tool-agents").join("worktrail");
    let left: Vec<String> = std::fs::read_dir(&tool).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
    assert!(left.is_empty(), "{left:?}");
}

#[test]
fn the_test_address_opens_one_address_of_this_machine_and_only_from_the_shell() {
    let s = Setup::new("test-address");
    let net = Net::default();
    let open = s.config(&[("WORKTRAIL_TEST_WEB_URL", "http://127.0.0.1:8123")]);
    assert_eq!(web::read(&Context::system(&open).with_web(&net), "http://127.0.0.1:8123/page").unwrap()["title"], "T");
    assert_eq!(*net.fetched.lock().unwrap(), vec![("http://127.0.0.1:8123/page".to_string(), vec![ip("127.0.0.1")])]);
    // Another port, another address of this machine, https, and a name for it stay refused.
    for url in ["http://127.0.0.1:8124/page", "http://127.0.0.2:8123/page", "https://127.0.0.1:8123/page", "http://localhost:8123/page", "http://[::1]:8123/page", "http://10.0.0.1:8123/page"] {
        assert!(refused(&open, &net, url).contains(PRIVATE), "{url}");
    }
    assert_eq!(net.fetched.lock().unwrap().len(), 1);

    // Anything but http://127.0.0.1:<port> is an error, never ignored and never taken.
    for wrong in ["https://127.0.0.1:8123", "http://localhost:8123", "http://127.0.0.1", "http://10.0.0.1:80", "http://127.0.0.1:8123@evil.example", "http://127.0.0.1:8123/?x", "http://example.com"] {
        let config = s.config(&[("WORKTRAIL_TEST_WEB_URL", wrong)]);
        let error = web::read(&Context::system(&config).with_web(&net), "http://public.example/page").unwrap_err();
        assert_eq!(error.kind, "config", "{wrong}");
        assert!(error.message.contains("only for tests"), "{wrong}");
        let config = s.config(&[("WORKTRAIL_TEST_TAVILY_URL", wrong), ("TAVILY_API_KEY", "good-key")]);
        assert_eq!(web::search(&Context::system(&config).with_web(&net), "a", &web::SearchOptions::default()).unwrap_err().kind, "config", "{wrong}");
    }
    assert_eq!(net.fetched.lock().unwrap().len(), 1);
    assert!(net.posted.lock().unwrap().is_empty());

    // A settings file cannot give it: this machine stays closed.
    std::fs::write(s.tool_file(), "WORKTRAIL_TEST_WEB_URL=http://127.0.0.1:8123\n").unwrap();
    let from_file = s.config(&[]);
    assert!(refused(&from_file, &net, "http://127.0.0.1:8123/page").contains(PRIVATE));
    assert_eq!(net.fetched.lock().unwrap().len(), 1);
    std::fs::remove_file(s.tool_file()).unwrap();
}

#[test]
fn a_search_sends_the_query_only_and_the_key_is_never_shown() {
    let s = Setup::new("search");
    let net = Net::default();
    // Without a key nothing is sent.
    let none = s.config(&[]);
    let error = web::search(&Context::system(&none).with_web(&net), "bank rates", &web::SearchOptions::default()).unwrap_err();
    assert_eq!(error.kind, "config");
    assert!(error.message.contains("TAVILY_API_KEY is not set"));
    assert!(net.posted.lock().unwrap().is_empty());

    let good = s.config(&[("TAVILY_API_KEY", "good-key")]);
    let sites = ["Example.com".to_string()];
    let found = web::search(&Context::system(&good).with_web(&net), "  bank rates ", &web::SearchOptions { top: Some(5.0), topic: Some("news"), since: Some("month"), sites: &sites }).unwrap();
    assert_eq!(found, serde_json::json!({ "query": "bank rates", "service": "tavily", "results": [{ "title": "One", "url": "https://example.com/1", "snippet": "Snippet", "date": "2026-12-01" }] }));
    assert!(!found.to_string().contains("good-key"));
    let (url, headers, body) = net.posted.lock().unwrap()[0].clone();
    assert_eq!(url, "https://api.tavily.com/search");
    assert_eq!(headers, [("Authorization".to_string(), "Bearer good-key".to_string()), ("Content-Type".to_string(), "application/json".to_string())]);
    assert_eq!(body, r#"{"query":"bank rates","max_results":5,"topic":"news","time_range":"month","include_domains":["example.com"]}"#);

    // A refused key is a `config` error that does not repeat it; a redirect is not followed.
    let bad = s.config(&[("TAVILY_API_KEY", "bad-key")]);
    let error = web::search(&Context::system(&bad).with_web(&net), "a", &web::SearchOptions::default()).unwrap_err();
    assert_eq!(error.kind, "config");
    assert!(!error.message.contains("bad-key"));
    let moved = s.config(&[("TAVILY_API_KEY", "moved-key")]);
    let error = web::search(&Context::system(&moved).with_web(&net), "a", &web::SearchOptions::default()).unwrap_err();
    assert_eq!((error.kind.as_str(), error.message.as_str()), ("web", "The search service did not answer: fetch failed."));

    // What is not a search is refused before anything is sent.
    let before = net.posted.lock().unwrap().len();
    let long = "x".repeat(401);
    let site = ["http://example.com/x".to_string()];
    let wrong: [(&str, web::SearchOptions); 7] = [
        ("", web::SearchOptions::default()),
        (&long, web::SearchOptions::default()),
        ("a", web::SearchOptions { top: Some(21.0), ..Default::default() }),
        ("a", web::SearchOptions { top: Some(0.0), ..Default::default() }),
        ("a", web::SearchOptions { top: Some(f64::NAN), ..Default::default() }),
        ("a", web::SearchOptions { topic: Some("sports"), ..Default::default() }),
        ("a", web::SearchOptions { sites: &site, ..Default::default() }),
    ];
    for (query, options) in &wrong {
        assert_eq!(web::search(&Context::system(&good).with_web(&net), query, options).unwrap_err().kind, "usage");
    }
    assert_eq!(net.posted.lock().unwrap().len(), before);
}
