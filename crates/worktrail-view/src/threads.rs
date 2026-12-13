//! Port of app/Sources/WorktreeKit/Markup.swift (from `EmailThread` to the end: conversations of saved emails and
//! of mailbox search results, and disclaimers grouped by what they say)

use std::collections::{HashMap, HashSet};

use crate::models::{DisclaimerPart, EmailDisclaimers, MailboxMessage, SavedEmail};
use crate::order;
use crate::text;

/// The saved emails of one conversation, oldest first.
#[derive(Debug, Clone, PartialEq)]
pub struct EmailThread {
    pub id: String,
    pub subject: String,
    pub messages: Vec<SavedEmail>,
}

impl EmailThread {
    pub fn latest(&self) -> &str {
        self.messages.last().and_then(|message| message.sent.as_deref()).unwrap_or("")
    }
}

/// Where an email stands in its conversation (the Swift's `(messages:, index:)`).
#[derive(Debug, Clone, PartialEq)]
pub struct ConversationPlace {
    pub messages: Vec<SavedEmail>,
    pub index: usize,
}

pub struct EmailThreads;

impl EmailThreads {
    /// Groups emails by the mailbox's conversation id (by subject without RE:/FW: when there is none), newest
    /// conversation first. Dates compare as text (Swift's `<`); the sorts are stable, as Swift's are in practice.
    pub fn group(emails: &[SavedEmail]) -> Vec<EmailThread> {
        let mut order_of: Vec<String> = Vec::new();
        let mut groups: HashMap<String, Vec<SavedEmail>> = HashMap::new();
        for email in emails {
            let key = match &email.conversation_id {
                Some(id) => format!("c:{id}"),
                None => format!("s:{}", text::lowercased(&Self::plain_subject(&email.subject))),
            };
            if !groups.contains_key(&key) {
                order_of.push(key.clone());
            }
            groups.entry(key).or_default().push(email.clone());
        }
        let mut threads: Vec<EmailThread> = order_of
            .into_iter()
            .map(|key| {
                let mut messages = groups.remove(&key).unwrap_or_default();
                messages.sort_by(|a, b| {
                    order::by_less(a, b, |a, b| {
                        order::swift(a.sent.as_deref().unwrap_or(""), b.sent.as_deref().unwrap_or("")).is_lt()
                    })
                });
                let subject = Self::plain_subject(messages.first().map_or("", |first| first.subject.as_str()));
                EmailThread { id: key, subject, messages }
            })
            .collect();
        threads.sort_by(|a, b| order::by_less(a, b, |a, b| order::swift(a.latest(), b.latest()).is_gt()));
        threads
    }

    /// A conversation's messages in the order they are shown: newest first, or oldest first. The conversation itself
    /// keeps them oldest first (its subject, its latest date and what the assistant is given depend on it).
    pub fn shown(messages: &[SavedEmail], newest_first: bool) -> Vec<SavedEmail> {
        if newest_first { messages.iter().rev().cloned().collect() } else { messages.to_vec() }
    }

    /// The conversation an email (`SavedEmail::id`) is in, among the emails of its own node, oldest first, and where
    /// it stands in it; None when the email is not among them.
    pub fn conversation(id: &str, emails: &[SavedEmail]) -> Option<ConversationPlace> {
        let email = emails.iter().find(|email| email.id() == id)?;
        let same_node: Vec<SavedEmail> = emails.iter().filter(|other| other.node == email.node).cloned().collect();
        let thread =
            Self::group(&same_node).into_iter().find(|thread| thread.messages.iter().any(|message| message.id() == id))?;
        let index = thread.messages.iter().position(|message| message.id() == id)?;
        Some(ConversationPlace { messages: thread.messages, index })
    }

    /// The subject without its "RE:", "FW:" and the like (English, Greek and German), however many there are.
    pub fn plain_subject(subject: &str) -> String {
        let mut text = text::trim_whitespaces(subject).to_string();
        let prefixes = ["re:", "fw:", "fwd:", "απ:", "πρθ:", "σχετ:", "aw:", "wg:"];
        while let Some(prefix) = prefixes.iter().find(|prefix| text::lowercased(&text).starts_with(*prefix)) {
            text = text::trim_whitespaces(text::drop_first(&text, prefix.chars().count())).to_string();
        }
        text
    }
}

/// Messages found in the mailbox that belong to one conversation, oldest first.
#[derive(Debug, Clone, PartialEq)]
pub struct MailboxThread {
    pub id: String,
    pub subject: String,
    pub messages: Vec<MailboxMessage>,
}

pub struct MailboxThreads;

impl MailboxThreads {
    /// Groups search results by conversation (by subject without RE:/FW: when there is no conversation id), the
    /// conversation with the newest message first.
    pub fn group(messages: &[MailboxMessage]) -> Vec<MailboxThread> {
        let mut order_of: Vec<String> = Vec::new();
        let mut groups: HashMap<String, Vec<MailboxMessage>> = HashMap::new();
        for message in messages {
            let key = match &message.conversation_id {
                Some(id) => format!("c:{id}"),
                None => format!("s:{}", text::lowercased(&EmailThreads::plain_subject(&message.subject))),
            };
            if !groups.contains_key(&key) {
                order_of.push(key.clone());
            }
            groups.entry(key).or_default().push(message.clone());
        }
        let received = |message: &MailboxMessage| message.received.clone().unwrap_or_default();
        let mut threads: Vec<MailboxThread> = order_of
            .into_iter()
            .map(|key| {
                let mut found = groups.remove(&key).unwrap_or_default();
                found.sort_by(|a, b| order::by_less(a, b, |a, b| order::swift(&received(a), &received(b)).is_lt()));
                let subject = EmailThreads::plain_subject(found.first().map_or("", |first| first.subject.as_str()));
                MailboxThread { id: key, subject, messages: found }
            })
            .collect();
        let newest = |thread: &MailboxThread| thread.messages.last().map(received).unwrap_or_default();
        threads.sort_by(|a, b| order::by_less(a, b, |a, b| order::swift(&newest(a), &newest(b)).is_gt()));
        threads
    }
}

/// One disclaimer as it appears in many emails: the parts whose text is the same once links, quote marks, spacing
/// and case are set aside.
#[derive(Debug, Clone, PartialEq)]
pub struct DisclaimerGroup {
    pub id: String,
    pub reasons: Vec<String>,
    /// The text of its first occurrence.
    pub text: String,
    pub occurrences: Vec<DisclaimerOccurrence>,
}

/// `DisclaimerGroup.Occurrence`
#[derive(Debug, Clone, PartialEq)]
pub struct DisclaimerOccurrence {
    /// The email's id in the app (`SavedEmail::id`).
    pub email: String,
    pub part: DisclaimerPart,
}

impl DisclaimerOccurrence {
    /// "<email id>|<part id>", as the sheet's selection holds it.
    pub fn key(&self) -> String {
        format!("{}|{}", self.email, self.part.id)
    }
}

impl DisclaimerGroup {
    /// In how many emails it was found.
    pub fn emails(&self) -> usize {
        self.occurrences.iter().map(|occurrence| occurrence.email.as_str()).collect::<HashSet<_>>().len()
    }
}

pub struct DisclaimerGroups;

impl DisclaimerGroups {
    /// Groups the parts of the given emails (each with its email's id), the group found in most emails first, then
    /// in the order they were met.
    pub fn group(items: &[(String, EmailDisclaimers)]) -> Vec<DisclaimerGroup> {
        let mut order_of: Vec<String> = Vec::new();
        let mut by_key: HashMap<String, DisclaimerGroup> = HashMap::new();
        for (email, found) in items {
            for part in &found.parts {
                let key = Self::normalized(&part.text);
                let group = by_key.entry(key.clone()).or_insert_with(|| {
                    order_of.push(key.clone());
                    DisclaimerGroup { id: key, reasons: part.reasons.clone(), text: part.text.clone(), occurrences: Vec::new() }
                });
                group.occurrences.push(DisclaimerOccurrence { email: email.clone(), part: part.clone() });
            }
        }
        let mut groups: Vec<(usize, DisclaimerGroup)> =
            order_of.into_iter().filter_map(|key| by_key.remove(&key)).enumerate().collect();
        // `($0.emails, -$0.offset) > ($1.emails, -$1.offset)`: more emails first, then the earlier.
        groups.sort_by(|(i, a), (j, b)| b.emails().cmp(&a.emails()).then(i.cmp(j)));
        groups.into_iter().map(|(_, group)| group).collect()
    }

    /// Without links (they carry per-message tokens), quote marks, rules, spacing and case. The Swift's four regular
    /// expressions, each replaced by a space in turn, are done by hand here: `<[^>\n]*>`, `https?://\S+`,
    /// `(?m)^[\s>]+`, `[_=+\-*~#]{3,}`; then `\s+` becomes one space, the ends are trimmed of spaces and tabs, and
    /// the text is lowercased. `\s` is Unicode's White_Space (as ICU's, measured: it takes U+000B and U+0085 too).
    pub fn normalized(text: &str) -> String {
        let t = Self::tags(text);
        let t = Self::links(&t);
        let t = Self::line_starts(&t);
        let t = Self::rules(&t);
        let t = Self::spaces(&t);
        text::lowercased(text::trim_whitespaces(&t))
    }

    /// `<[^>\n]*>` → " ".
    fn tags(text: &str) -> String {
        let mut out = String::with_capacity(text.len());
        let mut rest = text;
        while let Some(start) = rest.find('<') {
            out.push_str(&rest[..start]);
            let after = &rest[start + 1..];
            match after.find(['>', '\n']) {
                Some(end) if after.as_bytes()[end] == b'>' => {
                    out.push(' ');
                    rest = &after[end + 1..];
                }
                _ => {
                    out.push('<');
                    rest = after;
                }
            }
        }
        out.push_str(rest);
        out
    }

    /// `https?://\S+` → " ".
    fn links(text: &str) -> String {
        let mut out = String::with_capacity(text.len());
        let mut i = 0;
        while i < text.len() {
            let rest = &text[i..];
            let scheme = if rest.starts_with("https://") {
                8
            } else if rest.starts_with("http://") {
                7
            } else {
                0
            };
            if scheme > 0 {
                let tail = &rest[scheme..];
                let run = tail.find(char::is_whitespace).unwrap_or(tail.len());
                if run > 0 {
                    out.push(' ');
                    i += scheme + run;
                    continue;
                }
            }
            let c = rest.chars().next().expect("not at the end");
            out.push(c);
            i += c.len_utf8();
        }
        out
    }

    /// `(?m)^[\s>]+` → " ": a run of white space and ">" at the start of the text or after a line's end (ICU's line
    /// ends: \n, \u{B}, \u{C}, \r, \u{85}, \u{2028}, \u{2029}).
    fn line_starts(text: &str) -> String {
        let line_end = |c: char| matches!(c, '\n' | '\u{B}' | '\u{C}' | '\r' | '\u{85}' | '\u{2028}' | '\u{2029}');
        let member = |c: char| c == '>' || c.is_whitespace();
        let mut out = String::with_capacity(text.len());
        let mut previous: Option<char> = None;
        let mut chars = text.chars().peekable();
        while let Some(&c) = chars.peek() {
            let at_start = previous.is_none_or(line_end);
            if at_start && member(c) {
                let mut last = c;
                while let Some(&next) = chars.peek() {
                    if !member(next) {
                        break;
                    }
                    last = next;
                    chars.next();
                }
                out.push(' ');
                previous = Some(last);
            } else {
                out.push(c);
                previous = Some(c);
                chars.next();
            }
        }
        out
    }

    /// `[_=+\-*~#]{3,}` → " ".
    fn rules(text: &str) -> String {
        let rule = |c: char| matches!(c, '_' | '=' | '+' | '-' | '*' | '~' | '#');
        let mut out = String::with_capacity(text.len());
        let mut run = String::new();
        for c in text.chars() {
            if rule(c) {
                run.push(c);
                continue;
            }
            Self::end_rule(&mut out, &mut run);
            out.push(c);
        }
        Self::end_rule(&mut out, &mut run);
        out
    }

    fn end_rule(out: &mut String, run: &mut String) {
        if run.chars().count() >= 3 {
            out.push(' ');
        } else {
            out.push_str(run);
        }
        run.clear();
    }

    /// `\s+` → " ".
    fn spaces(text: &str) -> String {
        let mut out = String::with_capacity(text.len());
        let mut in_space = false;
        for c in text.chars() {
            if c.is_whitespace() {
                if !in_space {
                    out.push(' ');
                }
                in_space = true;
            } else {
                out.push(c);
                in_space = false;
            }
        }
        out
    }
}
