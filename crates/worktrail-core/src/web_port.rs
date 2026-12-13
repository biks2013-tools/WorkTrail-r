//! The port to the web (docs/design/project-design.md, section 7). The core decides what is asked and of whom:
//! it has a name resolved here, checks every address it stands for, and only then asks for the page, naming the
//! addresses the connection may be made to. What implements the port must connect to nothing else, follow no
//! redirect by itself, keep no cookies, use no proxy and add no header that names the tool or the user.

use std::net::IpAddr;

/// Why nothing came back.
#[derive(Debug, Clone, PartialEq)]
pub enum WebFailure {
    /// No answer within the time given.
    TimedOut,
    /// The site could not be reached; why, in the system's words.
    Unreached(String),
    /// It answered, and what it sent could not be read to its end.
    Broken(String),
}

/// One GET.
pub struct Get<'a> {
    /// The whole address, as the request names it.
    pub url: &'a str,
    /// The addresses the connection may be made to, tried in this order; never another one.
    pub addresses: &'a [IpAddr],
    pub headers: &'a [(&'a str, &'a str)],
    /// The bytes of the answer's body that are read, counted after unpacking (gzip, deflate, br); what is past
    /// them is left unread and `cut` says so.
    pub limit: usize,
    pub timeout_ms: u64,
}

#[derive(Debug, Clone, Default)]
pub struct Fetched {
    pub status: u16,
    /// As they came, the names in small letters.
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
    pub cut: bool,
}

impl Fetched {
    /// The first header of that name (small letters).
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers.iter().find(|(n, _)| n == name).map(|(_, v)| v.as_str())
    }
}

/// One POST of JSON, to a service whose address the core names itself (the search service).
pub struct Post<'a> {
    pub url: &'a str,
    pub headers: &'a [(&'a str, &'a str)],
    pub body: &'a str,
    pub timeout_ms: u64,
}

pub trait Web: Send + Sync {
    /// Every address a name stands for.
    fn resolve(&self, name: &str) -> Result<Vec<IpAddr>, String>;
    /// A redirect is an answer like any other: it is given back, not followed.
    fn get(&self, get: &Get) -> Result<Fetched, WebFailure>;
    /// The status and the body. A redirect is not followed.
    fn post(&self, post: &Post) -> Result<(u16, Vec<u8>), WebFailure>;
}

/// The port of a context that was given none: nothing is reached.
pub struct NoWeb;

impl Web for NoWeb {
    fn resolve(&self, _: &str) -> Result<Vec<IpAddr>, String> {
        Err("this program was started without a way to the web".to_string())
    }

    fn get(&self, _: &Get) -> Result<Fetched, WebFailure> {
        Err(WebFailure::Unreached("this program was started without a way to the web".to_string()))
    }

    fn post(&self, _: &Post) -> Result<(u16, Vec<u8>), WebFailure> {
        Err(WebFailure::Unreached("this program was started without a way to the web".to_string()))
    }
}
