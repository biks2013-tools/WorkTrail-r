//! The port `Web` on a real machine: one request over HTTP or HTTPS and its answer, by the `ureq` library.
//!
//! What the port promises is set here and not left to the library's defaults: no proxy (the library would take
//! one from the environment), no redirect followed, no cookies (the library's cookie store is not compiled in),
//! no header of its own that names a program (User-Agent and Accept are sent only when the core gives them), and
//! for a GET the connection goes only to the addresses the core checked: the library's own resolver is replaced
//! by one that answers with exactly those. The body is unpacked here (gzip, deflate, br) so that its limit counts
//! the bytes after unpacking, as upstream's does.

use std::io::Read;
use std::net::{IpAddr, SocketAddr, ToSocketAddrs};
use std::time::Duration;
use ureq::config::AutoHeaderValue;
use ureq::unversioned::resolver::{ResolvedSocketAddrs, Resolver};
use ureq::unversioned::transport::{DefaultConnector, NextTimeout};
use worktrail_core::web_port::{Fetched, Get, Post, Web, WebFailure};

/// Answers every question with the addresses it was made with: the ones the core allowed.
#[derive(Debug)]
struct Only(Vec<IpAddr>);

impl Resolver for Only {
    fn resolve(&self, uri: &ureq::http::Uri, _: &ureq::config::Config, _: NextTimeout) -> Result<ResolvedSocketAddrs, ureq::Error> {
        let port = uri.port_u16().unwrap_or(if uri.scheme_str() == Some("https") { 443 } else { 80 });
        let mut out = self.empty();
        for address in self.0.iter().take(16) {
            out.push(SocketAddr::new(*address, port));
        }
        if out.is_empty() {
            return Err(ureq::Error::HostNotFound);
        }
        Ok(out)
    }
}

fn config(timeout_ms: u64) -> ureq::config::Config {
    ureq::Agent::config_builder()
        .proxy(None)
        .max_redirects(0)
        .http_status_as_error(false)
        .user_agent(AutoHeaderValue::None)
        .accept(AutoHeaderValue::None)
        .accept_encoding(AutoHeaderValue::None)
        .timeout_global(Some(Duration::from_millis(timeout_ms)))
        .build()
}

fn timed_out(error: &std::io::Error) -> bool {
    error.kind() == std::io::ErrorKind::TimedOut || error.get_ref().and_then(|inner| inner.downcast_ref::<ureq::Error>()).is_some_and(|inner| matches!(inner, ureq::Error::Timeout(_)))
}

fn unreached(error: ureq::Error) -> WebFailure {
    match error {
        ureq::Error::Timeout(_) => WebFailure::TimedOut,
        ureq::Error::Io(error) if timed_out(&error) => WebFailure::TimedOut,
        other => WebFailure::Unreached(other.to_string()),
    }
}

/// Reads at most `limit` bytes; whether there was more.
fn read_capped(mut from: impl Read, limit: usize) -> Result<(Vec<u8>, bool), WebFailure> {
    let mut body = Vec::new();
    let mut chunk = [0u8; 16 * 1024];
    loop {
        match from.read(&mut chunk) {
            Ok(0) => return Ok((body, false)),
            Ok(n) => {
                body.extend_from_slice(&chunk[..n]);
                if body.len() > limit {
                    body.truncate(limit);
                    return Ok((body, true));
                }
            }
            Err(error) if error.kind() == std::io::ErrorKind::Interrupted => {}
            Err(error) if timed_out(&error) => return Err(WebFailure::TimedOut),
            Err(error) => return Err(WebFailure::Broken(error.to_string())),
        }
    }
}

pub struct SystemWeb;

impl Web for SystemWeb {
    fn resolve(&self, name: &str) -> Result<Vec<IpAddr>, String> {
        let found = (name, 0u16).to_socket_addrs().map_err(|error| error.to_string())?;
        let mut out: Vec<IpAddr> = Vec::new();
        for address in found.map(|a| a.ip()) {
            if !out.contains(&address) {
                out.push(address);
            }
        }
        Ok(out)
    }

    fn get(&self, get: &Get) -> Result<Fetched, WebFailure> {
        let agent = ureq::Agent::with_parts(config(get.timeout_ms), DefaultConnector::new(), Only(get.addresses.to_vec()));
        let mut request = agent.get(get.url);
        for (name, value) in get.headers {
            request = request.header(*name, *value);
        }
        let response = request.call().map_err(unreached)?;
        let status = response.status().as_u16();
        let headers: Vec<(String, String)> = response.headers().iter().map(|(name, value)| (name.as_str().to_ascii_lowercase(), String::from_utf8_lossy(value.as_bytes()).into_owned())).collect();
        let packed = headers.iter().find(|(name, _)| name == "content-encoding").map(|(_, value)| value.to_ascii_lowercase()).unwrap_or_default();
        let raw = response.into_body().into_reader();
        let (body, cut) = match packed.as_str() {
            "gzip" | "x-gzip" => read_capped(flate2::read::MultiGzDecoder::new(raw), get.limit),
            "deflate" => read_capped(flate2::read::ZlibDecoder::new(raw), get.limit),
            "br" => read_capped(brotli_decompressor::Decompressor::new(raw, 16 * 1024), get.limit),
            _ => read_capped(raw, get.limit),
        }?;
        Ok(Fetched { status, headers, body, cut })
    }

    fn post(&self, post: &Post) -> Result<(u16, Vec<u8>), WebFailure> {
        let agent: ureq::Agent = config(post.timeout_ms).into();
        let mut request = agent.post(post.url);
        for (name, value) in post.headers {
            request = request.header(*name, *value);
        }
        let response = request.send(post.body).map_err(unreached)?;
        let status = response.status().as_u16();
        // The answer of a search is small; what a service that is not one sends is not read without end.
        let (body, _) = read_capped(response.into_body().into_reader(), 20_000_000)?;
        Ok((status, body))
    }
}
