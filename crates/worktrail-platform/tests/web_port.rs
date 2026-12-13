//! The port to the web on a real machine, against a server of this test on 127.0.0.1 (nothing leaves the machine):
//! the connection goes to the address given and to no other, whatever the name in the address; a redirect is
//! given back, not followed; a proxy named in the environment is not used; nothing is sent that was not given;
//! packed bodies are unpacked and the limit counts what comes out.

use std::io::{BufRead, BufReader, Write};
use std::net::{IpAddr, TcpListener};
use std::sync::{Arc, Mutex};
use worktrail_core::web_port::{Get, Post, Web, WebFailure};
use worktrail_platform::SystemWeb;

fn unhex(hex: &str) -> Vec<u8> {
    (0..hex.len() / 2).map(|i| u8::from_str_radix(&hex[2 * i..2 * i + 2], 16).unwrap()).collect()
}

const GZIP: &str = "1f8b08000000000000132b484cce4e4d513837f1dca6739b150af0f0006ff228502a000000";
const DEFLATE: &str = "789c2b484cce4e4d513837f1dca6739b150af0f000b91b1519";
const BROTLI: &str = "1b2900f88dd4590d8ba315887346cace9620f4d4033609a9dd0e";
/// 3000 times "a".
const GZIP_BIG: &str = "1f8b0800000000000013edc13101000000c2a0aceb5fc21a1e40010000ef06c83cdc5eb80b0000";

/// Serves until the test ends; every request is kept as its lines (and its body as the last one).
fn serve() -> (u16, Arc<Mutex<Vec<Vec<String>>>>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let seen = Arc::new(Mutex::new(Vec::new()));
    let kept = seen.clone();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { continue };
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            let mut lines = Vec::new();
            let mut length = 0;
            loop {
                let mut line = String::new();
                if reader.read_line(&mut line).unwrap_or(0) == 0 || line.trim_end().is_empty() {
                    break;
                }
                if let Some(value) = line.to_lowercase().strip_prefix("content-length:") {
                    length = value.trim().parse().unwrap_or(0);
                }
                lines.push(line.trim_end().to_string());
            }
            let mut body = vec![0u8; length];
            std::io::Read::read_exact(&mut reader, &mut body).unwrap();
            lines.push(String::from_utf8_lossy(&body).into_owned());
            let path = lines[0].split(' ').nth(1).unwrap_or("").to_string();
            kept.lock().unwrap().push(lines);
            let (status, headers, body): (&str, String, Vec<u8>) = match path.as_str() {
                "/moved" => ("302 Found", "Location: /page\r\nSet-Cookie: a=b\r\n".to_string(), Vec::new()),
                "/gzip" => ("200 OK", "Content-Encoding: gzip\r\n".to_string(), unhex(GZIP)),
                "/x-gzip" => ("200 OK", "Content-Encoding: X-GZIP\r\n".to_string(), unhex(GZIP)),
                "/deflate" => ("200 OK", "Content-Encoding: deflate\r\n".to_string(), unhex(DEFLATE)),
                "/br" => ("200 OK", "Content-Encoding: br\r\n".to_string(), unhex(BROTLI)),
                "/big" => ("200 OK", "Content-Encoding: gzip\r\n".to_string(), unhex(GZIP_BIG)),
                "/broken" => ("200 OK", "Content-Encoding: gzip\r\n".to_string(), b"not packed at all".to_vec()),
                "/slow" => {
                    std::thread::sleep(std::time::Duration::from_millis(1500));
                    ("200 OK", String::new(), b"late".to_vec())
                }
                "/search" => ("432 Limit", "Content-Type: application/json\r\n".to_string(), br#"{"detail":{"error":"too much"}}"#.to_vec()),
                _ => ("200 OK", "Content-Type: text/html\r\nX-Two: a\r\nX-Two: b\r\n".to_string(), "plain Αβγ".as_bytes().to_vec()),
            };
            let _ = stream.write_all(format!("HTTP/1.1 {status}\r\n{headers}Content-Length: {}\r\nConnection: close\r\n\r\n", body.len()).as_bytes());
            let _ = stream.write_all(&body);
        }
    });
    (port, seen)
}

fn local() -> Vec<IpAddr> {
    vec!["127.0.0.1".parse().unwrap()]
}

#[test]
fn the_connection_goes_to_the_address_given_and_nothing_is_added_or_followed() {
    // A proxy named in the environment must not be used: with it in use every request here would fail.
    // SAFETY: this file's tests run in this one function, so nothing else reads the environment meanwhile.
    unsafe {
        for name in ["HTTP_PROXY", "http_proxy", "HTTPS_PROXY", "https_proxy", "ALL_PROXY", "all_proxy"] {
            std::env::set_var(name, "http://127.0.0.1:9");
        }
        std::env::remove_var("NO_PROXY");
        std::env::remove_var("no_proxy");
    }
    let (port, seen) = serve();
    let web = SystemWeb;
    let headers = [("User-Agent", "Mozilla/5.0 (compatible; page-reader)"), ("Accept", "text/html"), ("Accept-Encoding", "gzip, deflate, br"), ("Accept-Language", "en,*;q=0.5")];
    let get = |path: &str, limit: usize, timeout_ms: u64| {
        // A name that stands for nothing: the answer can only come from the address given.
        let url = format!("http://a-name-that-is-not-there.invalid:{port}{path}");
        web.get(&Get { url: &url, addresses: &local(), headers: &headers, limit, timeout_ms })
    };

    let page = get("/page", 1000, 5000).unwrap();
    assert_eq!((page.status, page.body.as_slice(), page.cut), (200, "plain Αβγ".as_bytes(), false));
    assert_eq!(page.header("content-type"), Some("text/html"));
    assert_eq!(page.header("x-two"), Some("a"));
    let asked = seen.lock().unwrap()[0].clone();
    assert_eq!(asked[0], "GET /page HTTP/1.1");
    let mut names: Vec<String> = asked[1..asked.len() - 1].iter().map(|line| line.split(':').next().unwrap().to_lowercase()).collect();
    names.sort();
    assert_eq!(names, ["accept", "accept-encoding", "accept-language", "host", "user-agent"], "{asked:?}");
    assert!(asked.contains(&format!("host: a-name-that-is-not-there.invalid:{port}")) || asked.contains(&format!("Host: a-name-that-is-not-there.invalid:{port}")), "{asked:?}");
    assert!(asked.iter().any(|line| line.to_lowercase() == "user-agent: mozilla/5.0 (compatible; page-reader)"));
    assert!(!asked.iter().any(|line| line.to_lowercase().contains("ureq") || line.to_lowercase().contains("worktrail")), "{asked:?}");

    // A redirect is an answer; the page it names is not asked for, and its cookie is not kept or sent.
    let moved = get("/moved", 1000, 5000).unwrap();
    assert_eq!((moved.status, moved.header("location")), (302, Some("/page")));
    assert_eq!(seen.lock().unwrap().len(), 2);
    get("/page", 1000, 5000).unwrap();
    assert!(!seen.lock().unwrap()[2].iter().any(|line| line.to_lowercase().starts_with("cookie")));

    // Packed bodies come out unpacked; the limit counts what comes out, and what is past it is cut.
    for path in ["/gzip", "/x-gzip", "/deflate", "/br"] {
        let packed = get(path, 1000, 5000).unwrap();
        assert_eq!((String::from_utf8_lossy(&packed.body).as_ref(), packed.cut), ("packed Αβγ ".repeat(3).as_str(), false), "{path}");
    }
    let big = get("/big", 1000, 5000).unwrap();
    assert_eq!((big.body.len(), big.cut, big.body.iter().all(|b| *b == b'a')), (1000, true, true));
    let whole = get("/big", 3000, 5000).unwrap();
    assert_eq!((whole.body.len(), whole.cut), (3000, false));
    assert!(matches!(get("/broken", 1000, 5000), Err(WebFailure::Broken(_))));
    assert_eq!(get("/slow", 1000, 300).unwrap_err(), WebFailure::TimedOut);

    // With no address allowed, or one where nothing listens, nothing is reached: the name is never looked up.
    let url = format!("http://127.0.0.1:{port}/page");
    let before = seen.lock().unwrap().len();
    assert!(matches!(web.get(&Get { url: &url, addresses: &[], headers: &headers, limit: 10, timeout_ms: 2000 }), Err(WebFailure::Unreached(_))));
    assert_eq!(seen.lock().unwrap().len(), before);

    // A POST: what was given, and nothing else.
    let url = format!("http://127.0.0.1:{port}/search");
    let (status, body) = web.post(&Post { url: &url, headers: &[("Authorization", "Bearer k"), ("Content-Type", "application/json")], body: r#"{"query":"q"}"#, timeout_ms: 5000 }).unwrap();
    assert_eq!((status, String::from_utf8_lossy(&body).as_ref()), (432, r#"{"detail":{"error":"too much"}}"#));
    let sent = seen.lock().unwrap().last().unwrap().clone();
    assert_eq!((sent[0].as_str(), sent.last().unwrap().as_str()), ("POST /search HTTP/1.1", r#"{"query":"q"}"#));
    let mut names: Vec<String> = sent[1..sent.len() - 1].iter().map(|line| line.split(':').next().unwrap().to_lowercase()).collect();
    names.sort();
    assert_eq!(names, ["authorization", "content-length", "content-type", "host"], "{sent:?}");

    // A name of this machine has addresses of this machine: what the core's check then refuses.
    assert!(web.resolve("localhost").unwrap().iter().all(|a| a.is_loopback()));
}
