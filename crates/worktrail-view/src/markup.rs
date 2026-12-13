//! Port of app/Sources/WorktreeKit/Markup.swift (lines 1–335: Markdown, code colouring and email quoting; the
//! rest of that file, conversations and disclaimers, is ported elsewhere).

use std::collections::HashSet;

use unicode_segmentation::UnicodeSegmentation;

use crate::swift::{
    components, contains, count, drop_first, drop_last, first, has_prefix, has_suffix, is_ascii, is_letter,
    is_number, lowercased, path_extension, trim_set, trim_whitespaces, trim_whitespaces_and_newlines,
};

// MARK: Markdown

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MarkdownListItem {
    pub depth: usize,
    /// "•" for a bullet, "1." and so on for a numbered item.
    pub marker: String,
    pub text: String,
    /// A task item's state, or None.
    pub checked: Option<bool>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MarkdownBlock {
    Heading(usize, String),
    Paragraph(String),
    List(Vec<MarkdownListItem>),
    Quote(Vec<MarkdownBlock>),
    Code { language: String, text: String },
    Table { header: Vec<String>, rows: Vec<Vec<String>> },
    Rule,
}

/// The block structure of a Markdown text. Inline marks (bold, links, code) stay in the strings.
pub struct Markdown;

struct Fence {
    mark: &'static str,
    language: String,
}

struct ListLine {
    indent: usize,
    marker: String,
    text: String,
}

impl Markdown {
    pub fn parse(text: &str) -> Vec<MarkdownBlock> {
        let text = text.replace("\r\n", "\n");
        let lines = components(&text, "\n");
        let mut blocks = Vec::new();
        let mut i = 0;
        while i < lines.len() {
            let line = lines[i];
            let trimmed = trim_whitespaces(line);
            if trimmed.is_empty() {
                i += 1;
                continue;
            }
            if let Some(fence) = Self::fence(trimmed) {
                let mut body: Vec<&str> = Vec::new();
                i += 1;
                while i < lines.len() && !has_prefix(trim_whitespaces(lines[i]), fence.mark) {
                    body.push(lines[i]);
                    i += 1;
                }
                i += 1;
                blocks.push(MarkdownBlock::Code { language: fence.language, text: body.join("\n") });
                continue;
            }
            if let Some(heading) = Self::heading(trimmed) {
                blocks.push(heading);
                i += 1;
                continue;
            }
            if Self::is_rule(trimmed) {
                blocks.push(MarkdownBlock::Rule);
                i += 1;
                continue;
            }
            if has_prefix(trimmed, ">") {
                let mut inner: Vec<&str> = Vec::new();
                while i < lines.len() {
                    let t = trim_whitespaces(lines[i]);
                    if !has_prefix(t, ">") {
                        break;
                    }
                    let mut rest = drop_first(t, 1);
                    if has_prefix(rest, " ") {
                        rest = drop_first(rest, 1);
                    }
                    inner.push(rest);
                    i += 1;
                }
                blocks.push(MarkdownBlock::Quote(Self::parse(&inner.join("\n"))));
                continue;
            }
            if contains(trimmed, "|") && i + 1 < lines.len() && Self::is_table_rule(lines[i + 1]) {
                let header = Self::cells(trimmed);
                let mut rows = Vec::new();
                i += 2;
                while i < lines.len() {
                    let t = trim_whitespaces(lines[i]);
                    if t.is_empty() || !contains(t, "|") {
                        break;
                    }
                    let mut row = Self::cells(t);
                    while row.len() < header.len() {
                        row.push(String::new());
                    }
                    row.truncate(header.len().max(1));
                    rows.push(row);
                    i += 1;
                }
                blocks.push(MarkdownBlock::Table { header, rows });
                continue;
            }
            if Self::list_item(line).is_some() {
                let mut items: Vec<MarkdownListItem> = Vec::new();
                let mut indents: Vec<usize> = Vec::new();
                while i < lines.len() {
                    if let Some(item) = Self::list_item(lines[i]) {
                        while let Some(&last) = indents.last() {
                            if last > item.indent {
                                indents.pop();
                            } else {
                                break;
                            }
                        }
                        if indents.last().is_none_or(|&last| last < item.indent) {
                            indents.push(item.indent);
                        }
                        let mut body = item.text;
                        let mut checked = None;
                        // As in Swift, each mark is tried on what the one before left: "[ ] [x] a" is checked.
                        for (mark, state) in [("[ ] ", false), ("[x] ", true), ("[X] ", true)] {
                            if has_prefix(&body, mark) {
                                checked = Some(state);
                                body = drop_first(&body, count(mark)).to_string();
                            }
                        }
                        items.push(MarkdownListItem { depth: indents.len() - 1, marker: item.marker, text: body, checked });
                        i += 1;
                    } else if trim_whitespaces(lines[i]).is_empty() {
                        // One empty line between items does not end the list.
                        if !(i + 1 < lines.len() && Self::list_item(lines[i + 1]).is_some()) {
                            break;
                        }
                        i += 1;
                    } else if (has_prefix(lines[i], " ") || has_prefix(lines[i], "\t")) && !items.is_empty() {
                        let last = items.pop().expect("an item");
                        items.push(MarkdownListItem {
                            depth: last.depth,
                            marker: last.marker,
                            text: last.text + " " + trim_whitespaces(lines[i]),
                            checked: last.checked,
                        });
                        i += 1;
                    } else {
                        break;
                    }
                }
                blocks.push(MarkdownBlock::List(items));
                continue;
            }
            let mut paragraph: Vec<&str> = Vec::new();
            while i < lines.len() {
                let t = trim_whitespaces(lines[i]);
                if t.is_empty()
                    || Self::fence(t).is_some()
                    || Self::heading(t).is_some()
                    || Self::is_rule(t)
                    || has_prefix(t, ">")
                    || Self::list_item(lines[i]).is_some()
                {
                    break;
                }
                if !paragraph.is_empty() && contains(t, "|") && i + 1 < lines.len() && Self::is_table_rule(lines[i + 1]) {
                    break;
                }
                paragraph.push(t);
                i += 1;
            }
            blocks.push(MarkdownBlock::Paragraph(paragraph.join("\n")));
        }
        blocks
    }

    fn fence(trimmed: &str) -> Option<Fence> {
        for mark in ["```", "~~~"] {
            if has_prefix(trimmed, mark) {
                return Some(Fence { mark, language: lowercased(trim_set(drop_first(trimmed, 3), "`~ ")) });
            }
        }
        None
    }

    fn heading(trimmed: &str) -> Option<MarkdownBlock> {
        let level = trimmed.graphemes(true).take_while(|&g| g == "#").count();
        if !(1..=6).contains(&level) || !has_prefix(drop_first(trimmed, level), " ") {
            return None;
        }
        let mut text = trim_whitespaces(drop_first(trimmed, level));
        while has_suffix(text, "#") {
            text = drop_last(text);
        }
        Some(MarkdownBlock::Heading(level, trim_whitespaces(text).to_string()))
    }

    fn is_rule(trimmed: &str) -> bool {
        let marks: Vec<&str> = trimmed.graphemes(true).filter(|&g| g != " ").collect();
        let Some(&first) = marks.first() else { return false };
        if marks.len() < 3 || !["-", "*", "_"].contains(&first) {
            return false;
        }
        marks.iter().all(|&g| g == first)
    }

    fn is_table_rule(line: &str) -> bool {
        let t = trim_whitespaces(line);
        contains(t, "-") && contains(t, "|") && t.graphemes(true).all(|g| ["|", "-", ":", " "].contains(&g))
    }

    fn cells(trimmed: &str) -> Vec<String> {
        let mut t = trimmed;
        if has_prefix(t, "|") {
            t = drop_first(t, 1);
        }
        if has_suffix(t, "|") {
            t = drop_last(t);
        }
        components(t, "|").into_iter().map(|cell| trim_whitespaces(cell).to_string()).collect()
    }

    fn list_item(line: &str) -> Option<ListLine> {
        let leading: Vec<&str> = line.graphemes(true).take_while(|&g| g == " " || g == "\t").collect();
        let indent = leading.iter().map(|&g| if g == "\t" { 4 } else { 1 }).sum();
        let rest = drop_first(line, leading.len());
        if let Some(first_mark) = first(rest)
            && ["-", "*", "+"].contains(&first_mark)
            && has_prefix(drop_first(rest, 1), " ")
        {
            return Some(ListLine { indent, marker: "•".to_string(), text: trim_whitespaces(drop_first(rest, 2)).to_string() });
        }
        let digits: Vec<&str> = rest.graphemes(true).take_while(|g| is_number(g)).collect();
        let after = drop_first(rest, digits.len());
        if !digits.is_empty()
            && digits.len() <= 9
            && let Some(dot) = first(after)
            && [".", ")"].contains(&dot)
            && has_prefix(drop_first(after, 1), " ")
        {
            return Some(ListLine {
                indent,
                marker: format!("{}.", digits.concat()),
                text: trim_whitespaces(drop_first(after, 2)).to_string(),
            });
        }
        None
    }
}

// MARK: Code

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CodeTokenKind {
    Plain,
    Keyword,
    String,
    Comment,
    Number,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CodeToken {
    pub text: String,
    pub kind: CodeTokenKind,
}

/// How a language's comments, strings and keywords look; enough to colour a file, not to parse it.
#[derive(Clone, Debug)]
pub struct CodeLanguage {
    pub name: String,
    keywords: HashSet<String>,
    line_comments: Vec<String>,
    block: Option<(String, String)>,
    /// Characters (graphemes).
    quotes: Vec<String>,
    case_insensitive: bool,
}

const C_LIKE: &[&str] = &["//"];
const SLASH_STAR: (&str, &str) = ("/*", "*/");

fn words(text: &str) -> HashSet<String> {
    text.split(' ').filter(|w| !w.is_empty()).map(str::to_string).collect()
}

impl CodeLanguage {
    fn new(
        name: &str,
        keywords: HashSet<String>,
        line_comments: &[&str],
        block: Option<(&str, &str)>,
        quotes: &[&str],
        case_insensitive: bool,
    ) -> CodeLanguage {
        CodeLanguage {
            name: name.to_string(),
            keywords,
            line_comments: line_comments.iter().map(|s| s.to_string()).collect(),
            block: block.map(|(start, end)| (start.to_string(), end.to_string())),
            quotes: quotes.iter().map(|s| s.to_string()).collect(),
            case_insensitive,
        }
    }

    fn script() -> CodeLanguage {
        CodeLanguage::new(
            "JavaScript / TypeScript",
            words("abstract any as async await boolean break case catch class const constructor continue debugger declare default delete do else enum export extends false finally for from function get if implements import in infer instanceof interface is keyof let module namespace never new null number object of override package private protected public readonly return satisfies set static string super switch symbol this throw true try type typeof undefined unique unknown var void while with yield"),
            C_LIKE, Some(SLASH_STAR), &["\"", "'", "`"], false)
    }

    /// The Swift `table` (extension → language), built for the one key asked instead of held in a global.
    fn table(key: &str) -> Option<CodeLanguage> {
        let has = |extensions: &str| extensions.split(' ').any(|e| e == key);
        if has("js mjs cjs jsx ts mts cts tsx javascript typescript") {
            return Some(Self::script());
        }
        if has("json") {
            return Some(CodeLanguage::new("JSON", words("true false null"), &[], None, &["\""], false));
        }
        if has("swift") {
            return Some(CodeLanguage::new("Swift", words("actor any as associatedtype async await break case catch class continue default defer deinit do else enum extension fallthrough false fileprivate final for func guard if import in indirect init inout internal is lazy let mutating nil nonisolated open operator override private protocol public repeat rethrows return self Self some static struct subscript super switch throw throws true try typealias var weak where while"), C_LIKE, Some(SLASH_STAR), &["\""], false));
        }
        if has("py python") {
            return Some(CodeLanguage::new("Python", words("False None True and as assert async await break class continue def del elif else except finally for from global if import in is lambda nonlocal not or pass raise return try while with yield self"), &["#"], None, &["\"", "'"], false));
        }
        if has("sh bash zsh shell") {
            return Some(CodeLanguage::new("Shell", words("if then else elif fi for while until do done case esac in function return local export readonly set unset echo exit cd source"), &["#"], None, &["\"", "'"], false));
        }
        if has("yaml yml toml ini") {
            return Some(CodeLanguage::new("Configuration", words("true false null yes no on off"), &["#"], None, &["\"", "'"], false));
        }
        if has("html htm xml") {
            return Some(CodeLanguage::new("Markup", HashSet::new(), &[], Some(("<!--", "-->")), &["\"", "'"], false));
        }
        if has("css scss") {
            return Some(CodeLanguage::new("CSS", words("important media import supports keyframes from to and not only"), C_LIKE, Some(SLASH_STAR), &["\"", "'"], false));
        }
        if has("sql") {
            return Some(CodeLanguage::new("SQL", words("select from where and or not null is in as join left right inner outer full on group by order having limit offset insert into values update set delete create table index view drop alter add column primary key foreign references unique default constraint union all distinct case when then else end exists between like asc desc with begin commit rollback"), &["--"], Some(SLASH_STAR), &["'", "\""], true));
        }
        if has("go rs java kt c h cpp hpp cs php") {
            let c_family = words("abstract auto bool boolean break byte case catch char class const continue default defer delete do double else enum explicit extends extern false final finally float fn for func go goto if impl implements import in include inline instanceof int interface internal let long loop map match mod mut namespace new nil null nullptr object operator override package private protected pub public range return select short signed sizeof static string struct super switch template this throw throws trait true try type typedef typename uint union unsigned use using val var virtual void volatile when where while");
            return Some(CodeLanguage::new("Code", c_family, C_LIKE, Some(SLASH_STAR), &["\"", "'", "`"], false));
        }
        if has("rb pl r lua ps1") {
            return Some(CodeLanguage::new("Code", words("and begin break case class def do else elsif end ensure false for function if in local module next nil not or redo rescue return self super then true unless until when while yield"), &["#"], None, &["\"", "'"], false));
        }
        None
    }

    /// The language of a file name's extension or of a code fence's label; None when it is not known.
    pub fn named(name: &str) -> Option<CodeLanguage> {
        let key = if contains(name, ".") { lowercased(path_extension(name)) } else { lowercased(name) };
        Self::table(&key)
    }

    pub fn tokens(&self, code: &str) -> Vec<CodeToken> {
        let chars: Vec<&str> = code.graphemes(true).collect();
        let mut out: Vec<CodeToken> = Vec::new();
        let mut plain = String::new();
        let mut i = 0;
        fn flush(out: &mut Vec<CodeToken>, plain: &mut String) {
            if !plain.is_empty() {
                out.push(CodeToken { text: std::mem::take(plain), kind: CodeTokenKind::Plain });
            }
        }
        let matches = |text: &str, index: usize| -> bool {
            let wanted: Vec<&str> = text.graphemes(true).collect();
            if index + wanted.len() > chars.len() {
                return false;
            }
            wanted.iter().enumerate().all(|(offset, &c)| chars[index + offset] == c)
        };
        let is_word = |c: &str| is_letter(c) || is_number(c) || c == "_" || c == "$";
        while i < chars.len() {
            let c = chars[i];
            if let Some((start, end)) = &self.block
                && matches(start, i)
            {
                flush(&mut out, &mut plain);
                let mut j = i + count(start);
                while j < chars.len() && !matches(end, j) {
                    j += 1;
                }
                j = chars.len().min(j + count(end));
                out.push(CodeToken { text: chars[i..j].concat(), kind: CodeTokenKind::Comment });
                i = j;
            } else if self.line_comments.iter().any(|comment| matches(comment, i)) {
                flush(&mut out, &mut plain);
                let mut j = i;
                // As in Swift, "\r\n" is one Character and not "\n": in a CRLF text a comment runs to the end.
                while j < chars.len() && chars[j] != "\n" {
                    j += 1;
                }
                out.push(CodeToken { text: chars[i..j].concat(), kind: CodeTokenKind::Comment });
                i = j;
            } else if self.quotes.iter().any(|q| q == c) {
                flush(&mut out, &mut plain);
                let mut j = i + 1;
                while j < chars.len() && chars[j] != c {
                    if chars[j] == "\\" {
                        j += 1;
                    } else if chars[j] == "\n" && c != "`" {
                        break;
                    }
                    j += 1;
                }
                j = chars.len().min(j + 1);
                out.push(CodeToken { text: chars[i..j].concat(), kind: CodeTokenKind::String });
                i = j;
            } else if is_number(c) && is_ascii(c) {
                flush(&mut out, &mut plain);
                let mut j = i;
                while j < chars.len() && (is_word(chars[j]) || chars[j] == ".") {
                    j += 1;
                }
                out.push(CodeToken { text: chars[i..j].concat(), kind: CodeTokenKind::Number });
                i = j;
            } else if is_letter(c) || c == "_" || c == "$" {
                let mut j = i;
                while j < chars.len() && is_word(chars[j]) {
                    j += 1;
                }
                let word = chars[i..j].concat();
                let key = if self.case_insensitive { lowercased(&word) } else { word.clone() };
                if self.keywords.contains(&key) {
                    flush(&mut out, &mut plain);
                    out.push(CodeToken { text: word, kind: CodeTokenKind::Keyword });
                } else {
                    plain += &word;
                }
                i = j;
            } else {
                plain.push_str(c);
                i += 1;
            }
        }
        flush(&mut out, &mut plain);
        out
    }
}

// MARK: Emails

/// A run of lines of an email's text at one depth of quoting: 0 is what the sender wrote, 1 what they answered,
/// and so on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EmailSegment {
    pub level: usize,
    pub text: String,
}

pub struct EmailBody;

const FROM_LABELS: &[&str] = &["From:", "Από:", "Von:", "De:"];
const NEXT_LABELS: &[&str] = &["Sent:", "Date:", "To:", "Απεστάλη:", "Ημερομηνία:", "Προς:", "Subject:", "Θέμα:"];

impl EmailBody {
    /// Splits an email's text by quoting depth: `>` marks, and the header lines mail programs put in front of the
    /// message that is answered.
    pub fn segments(text: &str) -> Vec<EmailSegment> {
        let text = text.replace("\r\n", "\n");
        let lines = components(&text, "\n");
        let mut out: Vec<(usize, Vec<&str>)> = Vec::new();
        let mut base = 0;
        for (index, line) in lines.iter().enumerate() {
            let mut rest = trim_whitespaces(line);
            let mut marks = 0;
            while has_prefix(rest, ">") {
                marks += 1;
                rest = drop_first(rest, 1);
                let spaces = rest.graphemes(true).take_while(|&g| g == " ").count();
                rest = drop_first(rest, spaces);
            }
            if marks == 0 && Self::starts_earlier_message(&lines, index) {
                base += 1;
            }
            let level = base + marks;
            match out.last_mut() {
                Some(last) if last.0 == level => last.1.push(rest),
                _ => out.push((level, vec![rest])),
            }
        }
        out.into_iter()
            .map(|(level, lines)| EmailSegment { level, text: trim_whitespaces_and_newlines(&lines.join("\n")).to_string() })
            .filter(|segment| !segment.text.is_empty())
            .collect()
    }

    fn starts_earlier_message(lines: &[&str], index: usize) -> bool {
        let t = trim_set(lines[index], " *_");
        if has_prefix(t, "-----") && contains(&lowercased(t), "original message") {
            return true;
        }
        if has_prefix(t, "-----") && contains(t, "Αρχικό μήνυμα") {
            return true;
        }
        if has_prefix(t, "On ") && has_suffix(t, "wrote:") {
            return true;
        }
        if has_prefix(t, "Στις ") && has_suffix(t, "έγραψε:") {
            return true;
        }
        if !FROM_LABELS.iter().any(|label| has_prefix(t, label)) {
            return false;
        }
        lines[(index + 1)..lines.len().min(index + 5)].iter().any(|next| {
            let n = trim_set(next, " *_");
            NEXT_LABELS.iter().any(|label| has_prefix(n, label))
        })
    }
}

/// One note of a node's notes file (`NoteEntry` of the Swift app): the line after "## " that opens it (its date, as
/// `note add` writes it) and its text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NoteEntry {
    pub heading: String,
    pub text: String,
}

impl NoteEntry {
    /// The notes, one entry per "## " heading. A "# " title before the first entry is left out; text before any
    /// heading is an entry with no heading. As `NoteEntry.parse` of the Swift app.
    pub fn parse(notes: &str) -> Vec<NoteEntry> {
        let mut entries: Vec<NoteEntry> = Vec::new();
        let mut heading = String::new();
        let mut lines: Vec<&str> = Vec::new();
        let close = |entries: &mut Vec<NoteEntry>, heading: &str, lines: &mut Vec<&str>| {
            let text = lines.join("\n").trim().to_string();
            if !text.is_empty() || !heading.is_empty() {
                entries.push(NoteEntry { heading: heading.to_string(), text });
            }
            lines.clear();
        };
        for line in notes.split('\n').map(|line| line.strip_suffix('\r').unwrap_or(line)) {
            if let Some(rest) = line.strip_prefix("## ") {
                close(&mut entries, &heading, &mut lines);
                heading = rest.to_string();
            } else if line.starts_with("# ") && entries.is_empty() && heading.is_empty() && lines.iter().all(|line| line.is_empty()) {
                continue;
            } else {
                lines.push(line);
            }
        }
        close(&mut entries, &heading, &mut lines);
        entries
    }
}

/// A Markdown text cut into pieces that can be drawn one at a time (a long file is drawn only where it is seen). A cut
/// falls on a blank line outside a fenced code block, once a piece has `size` bytes. A piece that grows past sixteen
/// times that with no such line (one very long paragraph or code block) is cut at a line's end anyway: a code block
/// cut so is closed at the end of the piece and opened again at the start of the next, so each piece stays whole
/// Markdown. Joined again, the pieces give the text back, but for those fence lines.
pub fn markdown_pieces(text: &str, size: usize) -> Vec<String> {
    let mut pieces = Vec::new();
    let mut piece = String::new();
    let mut fence: Option<String> = None;
    for line in text.split_inclusive('\n') {
        let bare = line.trim_end_matches(['\n', '\r']).trim_start();
        match &fence {
            Some(open) if bare.starts_with(open.as_str()) => fence = None,
            Some(_) => {}
            None if bare.starts_with("```") || bare.starts_with("~~~") => fence = Some(bare.chars().take_while(|c| *c == '`' || *c == '~').collect()),
            None => {}
        }
        piece.push_str(line);
        if fence.is_none() && bare.is_empty() && piece.len() >= size {
            pieces.push(std::mem::take(&mut piece));
        } else if piece.len() >= size.saturating_mul(16) && line.ends_with('\n') {
            if let Some(open) = &fence {
                piece.push_str(open);
                piece.push('\n');
                pieces.push(std::mem::take(&mut piece));
                piece.push_str(open);
                piece.push('\n');
            } else {
                pieces.push(std::mem::take(&mut piece));
            }
        }
    }
    if !piece.trim().is_empty() || pieces.is_empty() {
        pieces.push(piece);
    }
    pieces
}
