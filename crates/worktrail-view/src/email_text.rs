//! Port of app/Sources/WorktreeKit/EmailText.swift.
//!
//! Foundation's `URL` and `AttributedString` have no counterpart here: `Url` keeps what this file reads of a URL
//! (made by the rules `URL(string:)` follows on macOS, measured), and `EmailLinks::attributed` gives the runs of
//! text with their links.

use regex::Regex;

use crate::swift::{components, contains, count, drop_first, has_prefix, has_suffix, trim_whitespaces, trim_whitespaces_and_newlines};

/// The meeting an email is about, read from its text: Outlook's "When:" and "Where:" lines (in a forwarded
/// appointment) and the Teams block it puts at the end of an invitation.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct EmailMeeting {
    pub service: Option<String>,
    pub when: Option<String>,
    pub location: Option<String>,
    pub join: Option<Url>,
    pub meeting_id: Option<String>,
    pub passcode: Option<String>,
    pub dial_in: Option<String>,
}

impl EmailMeeting {
    pub fn new() -> EmailMeeting {
        EmailMeeting::default()
    }

    pub fn is_empty(&self) -> bool {
        self.service.is_none() && self.when.is_none() && self.location.is_none()
    }

    /// The meeting found in the text, and the text without the Teams block (the rest of it stays as it was).
    pub fn extract(text: &str) -> (Option<EmailMeeting>, String) {
        let patterns = Patterns::new();
        // As in Swift, "\r\n" is not turned into "\n" first: the lines of a CRLF text end with "\r".
        let lines = components(text, "\n");
        let mut meeting = EmailMeeting::new();
        for line in &lines {
            let t = trim_whitespaces(line);
            if meeting.when.is_none()
                && let Some(value) = Self::value(t, &["When:", "Πότε:", "Ώρα:"], &patterns)
            {
                meeting.when = Some(value);
            }
            if meeting.location.is_none()
                && let Some(value) = Self::value(t, &["Where:", "Πού:", "Τοποθεσία:", "Location:"], &patterns)
            {
                meeting.location = Some(value);
            }
        }
        let mut rest = lines.clone();
        if let Some((open, end)) = Self::teams_block(&lines) {
            meeting.service = Some("Microsoft Teams".to_string());
            for line in &lines[open..end] {
                let t = trim_whitespaces(line);
                if meeting.join.is_none() {
                    meeting.join = patterns.urls(t).into_iter().find(|url| {
                        url.host().is_some_and(|host| contains(host, "teams.microsoft.com") || contains(host, "teams.live.com"))
                    });
                }
                if meeting.meeting_id.is_none()
                    && let Some(value) = Self::value(t, &["Meeting ID:", "Αναγνωριστικό σύσκεψης:"], &patterns)
                {
                    meeting.meeting_id = Some(value);
                }
                if meeting.passcode.is_none()
                    && let Some(value) = Self::value(t, &["Passcode:", "Κωδικός πρόσβασης:"], &patterns)
                {
                    meeting.passcode = Some(value);
                }
                if meeting.dial_in.is_none() && contains(t, "<tel:") {
                    meeting.dial_in = Some(patterns.plain(t));
                }
            }
            rest.drain(open..end);
        }
        let rest_text = trim_whitespaces_and_newlines(&rest.join("\n")).to_string();
        (if meeting.is_empty() { None } else { Some(meeting) }, rest_text)
    }

    fn value(line: &str, labels: &[&str], patterns: &Patterns) -> Option<String> {
        for label in labels {
            if has_prefix(line, label) {
                let value = patterns.plain(drop_first(line, count(label)));
                let value = trim_whitespaces(&value);
                return if value.is_empty() { None } else { Some(value.to_string()) };
            }
        }
        None
    }

    fn is_rule(line: &str) -> bool {
        let t = trim_whitespaces(line);
        count(t) >= 10 && t.chars().all(|c| c == '_')
    }

    /// The lines of the Teams block (start, end exclusive): from the rule above "Microsoft Teams meeting" to the
    /// closing rule as long as the opening one (shorter rules inside it divide its parts), or to the end of the text.
    fn teams_block(lines: &[&str]) -> Option<(usize, usize)> {
        let headers = ["Microsoft Teams meeting", "Microsoft Teams Meeting", "Σύσκεψη Microsoft Teams", "Join the meeting now"];
        let header = lines.iter().position(|line| headers.iter().any(|h| contains(line, h)))?;
        let open = lines[..header].iter().rposition(|line| !trim_whitespaces(line).is_empty())?;
        if !Self::is_rule(lines[open]) {
            return None;
        }
        let width = count(trim_whitespaces(lines[open]));
        let close = lines[(header + 1)..]
            .iter()
            .position(|line| Self::is_rule(line) && count(trim_whitespaces(line)) >= width)
            .map(|offset| header + 1 + offset);
        Some((open, close.unwrap_or(lines.len() - 1) + 1))
    }
}

/// A run of text and the address it opens, if any: what Swift's `AttributedString` runs held.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LinkRun {
    pub text: String,
    pub link: Option<Url>,
}

/// Links in the plain text Outlook gives: "label<https://…>", where the address is often a Safe Links wrapper.
pub struct EmailLinks;

/// The two expressions, compiled once for each public call (no global).
struct Patterns {
    // "label<scheme:…>": the label is the run of non-space characters right before it.
    pattern: Regex,
    bare: Regex,
}

impl Patterns {
    fn new() -> Patterns {
        // ICU's `\s` under NSRegularExpression is the White_Space property (measured), which is the regex crate's.
        Patterns {
            pattern: Regex::new(r"(\S*)<((?:https?|mailto|tel):[^>\s]+)>").expect("pattern"),
            bare: Regex::new(r#"https?://[^\s<>"]+"#).expect("pattern"),
        }
    }

    fn urls(&self, line: &str) -> Vec<Url> {
        self.bare.find_iter(line).filter_map(|m| Url::parse(m.as_str())).map(|url| EmailLinks::unwrap(&url)).collect()
    }

    fn plain(&self, text: &str) -> String {
        self.pieces(text).into_iter().map(|piece| piece.text).collect()
    }

    fn pieces(&self, text: &str) -> Vec<LinkRun> {
        let mut pieces: Vec<LinkRun> = Vec::new();
        let mut cursor = 0;
        let add_plain = |pieces: &mut Vec<LinkRun>, chunk: &str| {
            if chunk.is_empty() {
                return;
            }
            // Bare addresses in the plain part.
            let mut at = 0;
            for m in self.bare.find_iter(chunk) {
                let Some(url) = Url::parse(m.as_str()) else { continue };
                if at < m.start() {
                    pieces.push(LinkRun { text: chunk[at..m.start()].to_string(), link: None });
                }
                let target = EmailLinks::unwrap(&url);
                let shown = if target == url { m.as_str().to_string() } else { target.absolute_string().to_string() };
                pieces.push(LinkRun { text: shown, link: Some(target) });
                at = m.end();
            }
            if at < chunk.len() {
                pieces.push(LinkRun { text: chunk[at..].to_string(), link: None });
            }
        };
        for caps in self.pattern.captures_iter(text) {
            let (Some(whole), Some(label), Some(address)) = (caps.get(0), caps.get(1), caps.get(2)) else { continue };
            let Some(url) = Url::parse(address.as_str()) else { continue };
            add_plain(&mut pieces, &text[cursor..whole.start()]);
            let target = EmailLinks::unwrap(&url);
            if label.as_str().is_empty() {
                let shown = if target.scheme() == Some("mailto") || target.scheme() == Some("tel") {
                    let whole = target.absolute_string();
                    whole.find(':').map_or("", |colon| &whole[colon + 1..]).to_string()
                } else {
                    target.absolute_string().to_string()
                };
                pieces.push(LinkRun { text: shown, link: Some(target) });
            } else {
                pieces.push(LinkRun { text: label.as_str().to_string(), link: Some(target) });
            }
            cursor = whole.end();
        }
        add_plain(&mut pieces, &text[cursor..]);
        pieces
    }
}

impl EmailLinks {
    /// The address a Safe Links wrapper points to; any other address as it is.
    pub fn unwrap(url: &Url) -> Url {
        let Some(host) = url.host() else { return url.clone() };
        if !has_suffix(host, "safelinks.protection.outlook.com") {
            return url.clone();
        }
        let target = url
            .query_items()
            .and_then(|items| items.into_iter().find(|(name, _)| name == "url"))
            .and_then(|(_, value)| value);
        match target.and_then(|target| Url::parse(&target)) {
            Some(real) => real,
            None => url.clone(),
        }
    }

    /// The addresses in a line, unwrapped, in order.
    pub fn urls(line: &str) -> Vec<Url> {
        Patterns::new().urls(line)
    }

    /// The text with the "<…>" addresses taken out and long wrapped addresses shown as their target.
    pub fn plain(text: &str) -> String {
        Patterns::new().plain(text)
    }

    /// The text with its links: a label keeps its words and opens the unwrapped address; a bare address is shown
    /// as the address it points to. As in an `AttributedString`, neighbouring runs with the same link are one run,
    /// and a run has some text.
    pub fn attributed(text: &str) -> Vec<LinkRun> {
        let mut runs: Vec<LinkRun> = Vec::new();
        for piece in Patterns::new().pieces(text) {
            if piece.text.is_empty() {
                continue;
            }
            match runs.last_mut() {
                Some(last) if last.link == piece.link => last.text += &piece.text,
                _ => runs.push(piece),
            }
        }
        runs
    }
}

// MARK: URL

/// What this code reads of a Foundation `URL`: made by `Url::parse` with the rules `URL(string:)` follows on
/// macOS 14 and later (measured): characters that may not stand in a URL are percent-encoded, a non-ASCII host is
/// written in Punycode, and a host or port that cannot be one gives None.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Url {
    string: String,
    scheme: Option<String>,
    host: Option<String>,
    query: Option<String>,
}

impl std::fmt::Display for Url {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.string)
    }
}

impl Url {
    /// `URL(string:)`.
    pub fn parse(input: &str) -> Option<Url> {
        if input.is_empty() {
            return None;
        }
        let (scheme, mut rest) = split_scheme(input);
        let mut string = String::new();
        if let Some(scheme) = scheme {
            string.push_str(scheme);
            string.push(':');
        }
        let mut host = None;
        if let Some(after) = rest.strip_prefix("//") {
            let end = after.find(['/', '?', '#']).unwrap_or(after.len());
            let authority = &after[..end];
            rest = &after[end..];
            string.push_str("//");
            let (userinfo, host_port) = match authority.rfind('@') {
                Some(at) => (Some(&authority[..at]), &authority[at + 1..]),
                None => (None, authority),
            };
            if let Some(userinfo) = userinfo {
                string.push_str(&encode(userinfo, "@"));
                string.push('@');
            }
            let (name, port) = if host_port.starts_with('[') {
                let close = host_port.find(']')?;
                let inside = &host_port[1..close];
                if !inside.chars().all(|c| c.is_ascii_hexdigit() || c == ':' || c == '.') {
                    return None;
                }
                (&host_port[..=close], &host_port[close + 1..])
            } else {
                match host_port.find(':') {
                    Some(colon) => (&host_port[..colon], &host_port[colon..]),
                    None => (host_port, ""),
                }
            };
            if !port.is_empty() && !(port.starts_with(':') && port[1..].chars().all(|c| c.is_ascii_digit())) {
                return None;
            }
            let written = if name.starts_with('[') { name.to_string() } else { host_name(name)? };
            string.push_str(&written);
            string.push_str(port);
            let shown = written.trim_start_matches('[').trim_end_matches(']');
            if !shown.is_empty() {
                host = Some(String::from_utf8(percent_decode(shown)).ok()?);
            }
        }
        let path_end = rest.find(['?', '#']).unwrap_or(rest.len());
        string.push_str(&encode(&rest[..path_end], ""));
        rest = &rest[path_end..];
        let mut query = None;
        if let Some(after) = rest.strip_prefix('?') {
            let end = after.find('#').unwrap_or(after.len());
            let encoded = encode(&after[..end], "");
            string.push('?');
            string.push_str(&encoded);
            query = Some(encoded);
            rest = &after[end..];
        }
        if let Some(fragment) = rest.strip_prefix('#') {
            string.push('#');
            string.push_str(&encode(fragment, "#"));
        }
        Some(Url { string, scheme: scheme.map(str::to_string), host, query })
    }

    /// `absoluteString`.
    pub fn absolute_string(&self) -> &str {
        &self.string
    }

    /// `scheme`, as written.
    pub fn scheme(&self) -> Option<&str> {
        self.scheme.as_deref()
    }

    /// `host`, percent-decoded, without the brackets of an IPv6 address.
    pub fn host(&self) -> Option<&str> {
        self.host.as_deref()
    }

    /// `URLComponents(url:resolvingAgainstBaseURL: false)?.queryItems`: names and values percent-decoded ("+" stays),
    /// a value None when there is no "=" or it does not decode as UTF-8.
    pub fn query_items(&self) -> Option<Vec<(String, Option<String>)>> {
        let query = self.query.as_deref()?;
        if query.is_empty() {
            return Some(Vec::new());
        }
        Some(
            query
                .split('&')
                .map(|item| match item.find('=') {
                    Some(eq) => (
                        String::from_utf8_lossy(&percent_decode(&item[..eq])).into_owned(),
                        String::from_utf8(percent_decode(&item[eq + 1..])).ok(),
                    ),
                    None => (String::from_utf8_lossy(&percent_decode(item)).into_owned(), None),
                })
                .collect(),
        )
    }
}

fn split_scheme(input: &str) -> (Option<&str>, &str) {
    let Some(colon) = input.find(':') else { return (None, input) };
    let candidate = &input[..colon];
    let mut chars = candidate.chars();
    let valid = chars.next().is_some_and(|c| c.is_ascii_alphabetic())
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '+' || c == '-' || c == '.');
    if valid { (Some(candidate), &input[colon + 1..]) } else { (None, input) }
}

fn is_hex_pair(bytes: &[u8], at: usize) -> bool {
    at + 1 < bytes.len() && bytes[at].is_ascii_hexdigit() && bytes[at + 1].is_ascii_hexdigit()
}

/// Percent-encodes what `URL(string:)` encodes in a path, query, fragment or user part (measured): spaces,
/// controls, `"<>[\]^`{|}`, a `%` not followed by two hex digits, non-ASCII characters, and `extra`.
fn encode(part: &str, extra: &str) -> String {
    let bytes = part.as_bytes();
    let mut out = String::with_capacity(part.len());
    for (at, c) in part.char_indices() {
        let encoded = if c == '%' {
            !is_hex_pair(bytes, at + 1)
        } else {
            !c.is_ascii() || c.is_ascii_control() || " \"<>[\\]^`{|}".contains(c) || extra.contains(c)
        };
        if encoded {
            let mut buffer = [0u8; 4];
            for byte in c.encode_utf8(&mut buffer).bytes() {
                out.push_str(&format!("%{byte:02X}"));
            }
        } else {
            out.push(c);
        }
    }
    out
}

fn percent_decode(text: &str) -> Vec<u8> {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && is_hex_pair(bytes, i + 1) {
            let hex = std::str::from_utf8(&bytes[i + 1..i + 3]).expect("ASCII");
            out.push(u8::from_str_radix(hex, 16).expect("hex"));
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    out
}

/// A host name as `URL(string:)` writes it: ASCII as it is; with any non-ASCII character, lowercased and each
/// non-ASCII label in Punycode (IDNA's mapping and normalization are not done). None when a character may not be
/// in a host.
fn host_name(name: &str) -> Option<String> {
    let bytes = name.as_bytes();
    for (at, c) in name.char_indices() {
        let allowed = !c.is_ascii() || c.is_ascii_alphanumeric() || "-._~!$&'()*+,;=".contains(c) || (c == '%' && is_hex_pair(bytes, at + 1));
        if !allowed {
            return None;
        }
    }
    if name.is_ascii() {
        return Some(name.to_string());
    }
    let lower: String = name.chars().flat_map(char::to_lowercase).collect();
    let labels: Option<Vec<String>> = lower
        .split('.')
        .map(|label| if label.is_ascii() { Some(label.to_string()) } else { punycode(label).map(|code| format!("xn--{code}")) })
        .collect();
    Some(labels?.join("."))
}

/// RFC 3492 encoding.
fn punycode(label: &str) -> Option<String> {
    const BASE: u32 = 36;
    const TMIN: u32 = 1;
    const TMAX: u32 = 26;
    const SKEW: u32 = 38;
    const DAMP: u32 = 700;
    fn digit(d: u32) -> char {
        if d < 26 { char::from(b'a' + d as u8) } else { char::from(b'0' + (d - 26) as u8) }
    }
    fn adapt(delta: u32, points: u32, first: bool) -> u32 {
        let mut delta = if first { delta / DAMP } else { delta / 2 };
        delta += delta / points;
        let mut k = 0;
        while delta > ((BASE - TMIN) * TMAX) / 2 {
            delta /= BASE - TMIN;
            k += BASE;
        }
        k + (BASE - TMIN + 1) * delta / (delta + SKEW)
    }
    let input: Vec<u32> = label.chars().map(u32::from).collect();
    let mut output: String = label.chars().filter(char::is_ascii).collect();
    let basic = output.len() as u32;
    let mut handled = basic;
    if basic > 0 {
        output.push('-');
    }
    let mut n: u32 = 128;
    let mut delta: u32 = 0;
    let mut bias: u32 = 72;
    while (handled as usize) < input.len() {
        let m = *input.iter().filter(|&&c| c >= n).min()?;
        delta = delta.checked_add((m - n).checked_mul(handled + 1)?)?;
        n = m;
        for &c in &input {
            if c < n {
                delta = delta.checked_add(1)?;
            }
            if c == n {
                let mut q = delta;
                let mut k = BASE;
                loop {
                    let t = if k <= bias { TMIN } else if k >= bias + TMAX { TMAX } else { k - bias };
                    if q < t {
                        break;
                    }
                    output.push(digit(t + (q - t) % (BASE - t)));
                    q = (q - t) / (BASE - t);
                    k += BASE;
                }
                output.push(digit(q));
                bias = adapt(delta, handled + 1, handled == basic);
                delta = 0;
                handled += 1;
            }
        }
        delta += 1;
        n += 1;
    }
    Some(output)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn urls_are_made_as_foundation_makes_them() {
        // Expected values measured with URL(string:) on macOS.
        for (input, expected, host) in [
            ("https://a.com/x{y}", Some("https://a.com/x%7By%7D"), Some("a.com")),
            ("https://a b", None, None),
            ("tel:+302100000000,,111222333", Some("tel:+302100000000,,111222333"), None),
            ("https://ά.gr/α", Some("https://xn--hxa.gr/%CE%B1"), Some("xn--hxa.gr")),
            ("https://", Some("https://"), None),
            ("http://[bad", None, None),
            ("https://a.com/%zz", Some("https://a.com/%25zz"), Some("a.com")),
            ("https://a.com/x|y^z`w\\v", Some("https://a.com/x%7Cy%5Ez%60w%5Cv"), Some("a.com")),
            ("HTTPS://A.COM/X", Some("HTTPS://A.COM/X"), Some("A.COM")),
            ("https://u:p@a.com:8080/x?y#z", Some("https://u:p@a.com:8080/x?y#z"), Some("a.com")),
            ("https://a.com/x#y#z", Some("https://a.com/x#y%23z"), Some("a.com")),
            ("http://a.com/é?q=ü", Some("http://a.com/%C3%A9?q=%C3%BC"), Some("a.com")),
            ("https://a.com:abc/", None, None),
            ("https://ex%41mple.com/", Some("https://ex%41mple.com/"), Some("exAmple.com")),
            ("https://ΑΒΓ.gr/", Some("https://xn--mxacd.gr/"), Some("xn--mxacd.gr")),
            ("https://ΑΒΓ.GR/", Some("https://xn--mxacd.gr/"), Some("xn--mxacd.gr")),
            ("https://Ab.ΓΔ.Com/", Some("https://ab.xn--oxac.com/"), Some("ab.xn--oxac.com")),
            ("https://straße.de/", Some("https://xn--strae-oqa.de/"), Some("xn--strae-oqa.de")),
            ("https://😀.com/", Some("https://xn--e28h.com/"), Some("xn--e28h.com")),
            ("https://Δοκιμή.gr/?url=x", Some("https://xn--jxalpdlp.gr/?url=x"), Some("xn--jxalpdlp.gr")),
            ("https://a.com/x\u{A0}y", Some("https://a.com/x%C2%A0y"), Some("a.com")),
            ("https://[::1]/x", Some("https://[::1]/x"), Some("::1")),
            ("tel:+30 21", Some("tel:+30%2021"), None),
            ("https://a.com:/x", Some("https://a.com:/x"), Some("a.com")),
            ("https://a,b.com/x", Some("https://a,b.com/x"), Some("a,b.com")),
            ("https://a.com\\b/c", None, None),
            ("https://%CE%B1.gr/", Some("https://%CE%B1.gr/"), Some("α.gr")),
            ("mailto:a\"b@c.d", Some("mailto:a%22b@c.d"), None),
            ("", None, None),
        ] {
            let url = Url::parse(input);
            assert_eq!(url.as_ref().map(Url::absolute_string), expected, "{input}");
            assert_eq!(url.as_ref().and_then(Url::host), host, "{input}");
        }
        let items = Url::parse("https://a.com/x?&url=").and_then(|u| u.query_items());
        assert_eq!(items, Some(vec![(String::new(), None), ("url".to_string(), Some(String::new()))]));
        assert_eq!(Url::parse("https://a.com/x?q=%C3").and_then(|u| u.query_items()), Some(vec![("q".to_string(), None)]));
        assert_eq!(Url::parse("https://a.com/x?").and_then(|u| u.query_items()), Some(vec![]));
        assert_eq!(Url::parse("https://a.com/x").and_then(|u| u.query_items()), None);
    }
}
