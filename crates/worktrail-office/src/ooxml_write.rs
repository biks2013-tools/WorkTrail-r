//! Word, Excel and PowerPoint files (.docx, .xlsx, .pptx) made from text, written straight as their XML parts
//! into a ZIP: a Word document from Markdown, a workbook and a presentation from JSON. Port of upstream's
//! `src/lib/ooxml-write.ts`; the parts are the same text, part for part (tests/ooxml_vectors.rs), but for the
//! name of the program in them.
//!
//! What they hold is plain on purpose (headings, paragraphs, lists, tables, emphasis, links; cells and formulas;
//! slides with a title, bullets and notes), so the user finishes the look in Office.

use crate::js::{self, jre, len16, number, round};
use crate::office_diagram::{DiagramSpec, diagram_paragraph, diagram_shapes, diagram_spec};
use crate::picture::Picture;
use crate::zip::{ZipFile, write_zip};
use serde_json::{Map, Value, json};

/// The name of the program in the files it makes (upstream: "worktree", "Worktree").
const CREATOR: &str = "worktrail";
const THEME_NAME: &str = "WorkTrail";

/// What is wrong with what a file was to be made of: a whole sentence.
#[derive(Debug, Clone, PartialEq)]
pub struct OfficeSpecError(pub String);

pub(crate) type Made<T> = Result<T, OfficeSpecError>;

pub(crate) fn wrong<T>(message: impl Into<String>) -> Made<T> {
    Err(OfficeSpecError(message.into()))
}

/// Gives the picture a document names (a file of the node); fails when there is none.
pub type Pictures<'a> = &'a dyn Fn(&str) -> Made<Picture>;

pub fn no_pictures(name: &str) -> Made<Picture> {
    wrong(format!("The picture \"{name}\" cannot be loaded here."))
}

pub fn esc(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            // Characters XML 1.0 does not allow.
            '\u{0}'..='\u{8}' | '\u{b}' | '\u{c}' | '\u{e}'..='\u{1f}' | '\u{fffe}' | '\u{ffff}' => {}
            c => out.push(c),
        }
    }
    out
}

const XML: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n";
const REL: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const PKG_REL: &str = "http://schemas.openxmlformats.org/package/2006/relationships";

struct Rel {
    id: String,
    kind: String,
    target: String,
    external: bool,
}

fn rel(id: impl Into<String>, kind: impl Into<String>, target: impl Into<String>) -> Rel {
    Rel { id: id.into(), kind: kind.into(), target: target.into(), external: false }
}

fn relationships(rels: &[Rel]) -> String {
    let inner: String = rels.iter().map(|r| format!("<Relationship Id=\"{}\" Type=\"{}\" Target=\"{}\"{}/>", r.id, r.kind, esc(&r.target), if r.external { " TargetMode=\"External\"" } else { "" })).collect();
    format!("{XML}<Relationships xmlns=\"{PKG_REL}\">{inner}</Relationships>")
}

fn content_types(overrides: &[(String, String)], media: &[Media]) -> String {
    let mut kinds: Vec<&str> = Vec::new();
    for m in media {
        for kind in std::iter::once(m.picture.kind).chain(m.picture.svg.is_some().then_some("svg")) {
            if !kinds.contains(&kind) {
                kinds.push(kind);
            }
        }
    }
    let defaults: String = kinds.iter().map(|k| format!("<Default Extension=\"{k}\" ContentType=\"image/{}\"/>", if *k == "svg" { "svg+xml" } else { k })).collect();
    let overrides: String = overrides.iter().map(|(part, kind)| format!("<Override PartName=\"{part}\" ContentType=\"{kind}\"/>")).collect();
    format!("{XML}<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\"><Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/>{defaults}<Default Extension=\"xml\" ContentType=\"application/xml\"/>{overrides}</Types>")
}

/* ---------- Pictures ---------- */

struct Media {
    /// 1, 2, …: its number among the file's pictures; the same picture named twice is kept once.
    n: usize,
    name: String,
    picture: Picture,
}

const EMU_PER_PX: f64 = 9525.0;

fn image_rel() -> String {
    format!("{REL}/image")
}

fn media_of(list: &mut Vec<Media>, name: &str, pictures: Pictures) -> Made<usize> {
    if let Some(at) = list.iter().position(|m| m.name == name) {
        return Ok(at);
    }
    let media = Media { n: list.len() + 1, name: name.to_string(), picture: pictures(name)? };
    list.push(media);
    Ok(list.len() - 1)
}

/// The media parts under `folder` ("word/media").
fn media_parts(list: &[Media], folder: &str) -> Vec<(String, Vec<u8>)> {
    let mut parts = Vec::new();
    for m in list {
        parts.push((format!("{folder}/image{}.{}", m.n, m.picture.kind), m.picture.data.clone()));
        if let Some(svg) = &m.picture.svg {
            parts.push((format!("{folder}/image{}.svg", m.n), svg.clone()));
        }
    }
    parts
}

/// Their relationships from a part beside or under the media folder (`prefix`).
fn media_rels(list: &[&Media], prefix: &str) -> Vec<Rel> {
    let mut rels = Vec::new();
    for m in list {
        rels.push(rel(format!("rIdImage{}", m.n), image_rel(), format!("{prefix}media/image{}.{}", m.n, m.picture.kind)));
        if m.picture.svg.is_some() {
            rels.push(rel(format!("rIdSvg{}", m.n), image_rel(), format!("{prefix}media/image{}.svg", m.n)));
        }
    }
    rels
}

/// The picture's fill: the PNG or JPEG, and for a drawing the SVG it came from, which Office 2016 and later
/// draws instead.
fn blip(m: &Media) -> String {
    let svg = if m.picture.svg.is_some() {
        format!("<a:extLst><a:ext uri=\"{{96DAC541-7B7A-43D3-8B79-37D633B846F1}}\"><asvg:svgBlip xmlns:asvg=\"http://schemas.microsoft.com/office/drawing/2016/SVG/main\" r:embed=\"rIdSvg{}\"/></a:ext></a:extLst>", m.n)
    } else {
        String::new()
    };
    format!("<a:blip r:embed=\"rIdImage{}\">{svg}</a:blip><a:stretch><a:fillRect/></a:stretch>", m.n)
}

/// The largest size of the picture's shape within `max_w` × `max_h` (EMU); a small picture keeps its own size
/// unless `fill`.
fn fit(p: &Picture, max_w: f64, max_h: f64, fill: bool) -> (f64, f64) {
    let scale = (max_w / (p.width * EMU_PER_PX)).min(max_h / (p.height * EMU_PER_PX)).min(if fill { f64::INFINITY } else { 1.0 });
    (round(p.width * EMU_PER_PX * scale), round(p.height * EMU_PER_PX * scale))
}

/// `now`: the moment written into the file, "2026-12-12T10:00:00Z".
fn core_properties(title: &str, now: &str) -> String {
    format!(
        "{XML}<cp:coreProperties xmlns:cp=\"http://schemas.openxmlformats.org/package/2006/metadata/core-properties\" xmlns:dc=\"http://purl.org/dc/elements/1.1/\" xmlns:dcterms=\"http://purl.org/dc/terms/\" xmlns:xsi=\"http://www.w3.org/2001/XMLSchema-instance\"><dc:title>{}</dc:title><dc:creator>{CREATOR}</dc:creator><dcterms:created xsi:type=\"dcterms:W3CDTF\">{now}</dcterms:created><dcterms:modified xsi:type=\"dcterms:W3CDTF\">{now}</dcterms:modified></cp:coreProperties>",
        esc(title)
    )
}

fn core_type() -> (String, String) {
    ("/docProps/core.xml".to_string(), "application/vnd.openxmlformats-package.core-properties+xml".to_string())
}

fn core_rel() -> Rel {
    rel("rIdCore", format!("{PKG_REL}/metadata/core-properties"), "docProps/core.xml")
}

/* ---------- Inline Markdown: **bold**, *italic*, `code`, [text](url) ---------- */

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Span {
    pub text: String,
    pub bold: bool,
    pub italic: bool,
    pub code: bool,
    pub link: Option<String>,
}

fn line_end(c: char) -> bool {
    matches!(c, '\n' | '\r' | '\u{2028}' | '\u{2029}')
}

enum Inline {
    Bold(usize, usize),
    Italic(usize, usize),
    Code(usize, usize),
    /// The text's ends and the address's.
    Link(usize, usize, usize, usize),
}

/// Upstream's `INLINE` pattern at place `i`, by hand (it looks behind and ahead, which the `regex` library does
/// not): what matches there and where the match ends. The alternatives are tried in the pattern's order, and a
/// lazy part ends at the first place the rest matches.
fn inline_at(c: &[char], i: usize) -> Option<(Inline, usize)> {
    let at = |k: usize| c.get(k).copied();
    // \*\*(.+?)\*\*  and  __(.+?)__
    for mark in ['*', '_'] {
        if at(i) == Some(mark) && at(i + 1) == Some(mark) {
            let start = i + 2;
            if at(start).is_some_and(|ch| !line_end(ch)) {
                let mut j = start + 1;
                loop {
                    if at(j) == Some(mark) && at(j + 1) == Some(mark) {
                        return Some((Inline::Bold(start, j), j + 2));
                    }
                    if !at(j).is_some_and(|ch| !line_end(ch)) {
                        break;
                    }
                    j += 1;
                }
            }
        }
    }
    // (?<![\w*])\*(?![\s*])(.+?)(?<![\s*])\*(?!\*)  and  (?<![\w_])_(?![\s_])(.+?)(?<![\s_])_(?![\w_])
    for mark in ['*', '_'] {
        if at(i) != Some(mark) {
            continue;
        }
        let before_ok = i == 0 || !(js::is_word(c[i - 1]) || c[i - 1] == mark);
        let start = i + 1;
        let first_ok = at(start).is_some_and(|ch| !line_end(ch) && !js::is_space(ch) && ch != mark);
        if !before_ok || !first_ok {
            continue;
        }
        let mut j = start + 1;
        loop {
            let closes = at(j) == Some(mark) && !(js::is_space(c[j - 1]) || c[j - 1] == mark) && if mark == '*' { at(j + 1) != Some('*') } else { !at(j + 1).is_some_and(js::is_word) };
            if closes {
                return Some((Inline::Italic(start, j), j + 1));
            }
            if !at(j).is_some_and(|ch| !line_end(ch)) {
                break;
            }
            j += 1;
        }
    }
    // `([^`]+)`
    if at(i) == Some('`')
        && let Some(j) = (i + 1..c.len()).find(|j| c[*j] == '`').filter(|j| *j > i + 1) {
            return Some((Inline::Code(i + 1, j), j + 1));
        }
    // \[([^\]]+)\]\(([^)\s]+)\)
    if at(i) == Some('[')
        && let Some(j) = (i + 1..c.len()).find(|j| c[*j] == ']').filter(|j| *j > i + 1 && at(j + 1) == Some('(')) {
            let from = j + 2;
            let k = (from..c.len()).find(|k| c[*k] == ')' || js::is_space(c[*k])).unwrap_or(c.len());
            if k > from && at(k) == Some(')') {
                return Some((Inline::Link(i + 1, j, from, k), k + 1));
            }
        }
    None
}

pub fn spans(text: &str, style: &Span) -> Vec<Span> {
    let c: Vec<char> = text.chars().collect();
    let piece = |from: usize, to: usize| -> String { c[from..to].iter().collect() };
    let plain = |from: usize, to: usize| Span { text: piece(from, to), ..style.clone() };
    let mut out = Vec::new();
    let (mut last, mut i) = (0, 0);
    while i < c.len() {
        let Some((found, end)) = inline_at(&c, i) else {
            i += 1;
            continue;
        };
        if i > last {
            out.push(plain(last, i));
        }
        match found {
            Inline::Bold(a, b) => out.extend(spans(&piece(a, b), &Span { bold: true, ..style.clone() })),
            Inline::Italic(a, b) => out.extend(spans(&piece(a, b), &Span { italic: true, ..style.clone() })),
            Inline::Code(a, b) => out.push(Span { code: true, ..plain(a, b) }),
            Inline::Link(a, b, from, to) => out.extend(spans(&piece(a, b), &Span { link: Some(piece(from, to)), ..style.clone() })),
        }
        last = end;
        i = end;
    }
    if last < c.len() {
        out.push(plain(last, c.len()));
    }
    out.retain(|s| !s.text.is_empty());
    out
}

fn plain_spans(text: &str) -> Vec<Span> {
    spans(text, &Span::default())
}

/// A span as upstream's object, for a test that compares the two.
pub fn span_json(span: &Span) -> Value {
    let mut out = Map::new();
    out.insert("text".into(), json!(span.text));
    for (key, on) in [("bold", span.bold), ("italic", span.italic), ("code", span.code)] {
        if on {
            out.insert(key.into(), json!(true));
        }
    }
    if let Some(link) = &span.link {
        out.insert("link".into(), json!(link));
    }
    Value::Object(out)
}

/* ---------- Word, from Markdown ---------- */

#[derive(Debug, Clone, PartialEq)]
pub enum Block {
    Heading { level: usize, text: String },
    Paragraph { text: String },
    Item { ordered: bool, level: usize, text: String, list: usize },
    Quote { text: String },
    Code { text: String },
    Diagram { json: String },
    Picture { alt: String, src: String },
    Table { rows: Vec<Vec<String>>, align: Vec<&'static str> },
    Rule,
    Pagebreak,
}

/// A block as upstream's object, for a test that compares the two.
pub fn block_json(block: &Block) -> Value {
    match block {
        Block::Heading { level, text } => json!({ "kind": "heading", "level": level, "text": text }),
        Block::Paragraph { text } => json!({ "kind": "paragraph", "text": text }),
        Block::Item { ordered, level, text, list } => json!({ "kind": "item", "ordered": ordered, "level": level, "text": text, "list": list }),
        Block::Quote { text } => json!({ "kind": "quote", "text": text }),
        Block::Code { text } => json!({ "kind": "code", "text": text }),
        Block::Diagram { json } => json!({ "kind": "diagram", "json": json }),
        Block::Picture { alt, src } => json!({ "kind": "picture", "alt": alt, "src": src }),
        Block::Table { rows, align } => json!({ "kind": "table", "rows": rows, "align": align }),
        Block::Rule => json!({ "kind": "rule" }),
        Block::Pagebreak => json!({ "kind": "pagebreak" }),
    }
}

/// The cells of a table's line: cut at each "|" that no "\" stands before.
fn cells(line: &str) -> Vec<String> {
    let mut s: Vec<char> = js::trim(line).chars().collect();
    if s.first() == Some(&'|') {
        s.remove(0);
    }
    if s.last() == Some(&'|') && !(s.len() >= 2 && s[s.len() - 2] == '\\') {
        s.pop();
    }
    let mut parts = vec![String::new()];
    for (i, ch) in s.iter().enumerate() {
        if *ch == '|' && !(i > 0 && s[i - 1] == '\\') {
            parts.push(String::new());
        } else {
            parts.last_mut().expect("one part").push(*ch);
        }
    }
    parts.iter().map(|cell| js::trim(cell).replace("\\|", "|")).collect()
}

/// Upstream's `/^\s{0,3}([-*_])(\s*\1){2,}\s*$/`: three or more of one mark, with white space between them at most.
fn is_rule(line: &str) -> bool {
    let leading = line.chars().take_while(|c| js::is_space(*c)).count();
    let marks: Vec<char> = line.chars().filter(|c| !js::is_space(*c)).collect();
    leading <= 3 && marks.len() >= 3 && matches!(marks[0], '-' | '*' | '_') && marks.iter().all(|c| *c == marks[0])
}

pub fn markdown_blocks(markdown: &str) -> Vec<Block> {
    let text = markdown.replace("\r\n", "\n").replace('\r', "\n");
    let lines: Vec<&str> = text.split('\n').collect();
    let blank = |i: usize| js::trim(lines[i]).is_empty();
    let mut blocks: Vec<Block> = Vec::new();
    let mut paragraph: Vec<String> = Vec::new();
    let mut list = 0; // the current list run, 0 when none
    let mut lists = 0;
    fn flush(paragraph: &mut Vec<String>, blocks: &mut Vec<Block>) {
        if !paragraph.is_empty() {
            blocks.push(Block::Paragraph { text: paragraph.join(" ") });
        }
        paragraph.clear();
    }
    let mut i = 0;
    while i < lines.len() {
        let line = lines[i];
        if let Some(fence) = jre!(r"^{S}*(```|~~~)").captures(line) {
            flush(&mut paragraph, &mut blocks);
            list = 0;
            let mut code: Vec<&str> = Vec::new();
            i += 1;
            while i < lines.len() && !js::trim_start(lines[i]).starts_with(&fence[1]) {
                code.push(lines[i]);
                i += 1;
            }
            // A block named "diagram" holds a diagram's description (JSON), drawn with shapes.
            if jre!(r"(?i)^{S}*(```|~~~){S}*diagram{S}*$").is_match(line) {
                blocks.push(Block::Diagram { json: code.join("\n") });
            } else if code.is_empty() {
                blocks.push(Block::Code { text: String::new() });
            } else {
                blocks.extend(code.iter().map(|c| Block::Code { text: (*c).to_string() }));
            }
            i += 1;
            continue;
        }
        if let Some(picture) = jre!(r"^{S}*!\[([^\]]*)\]\({S}*<?([^)>]+?)>?{S}*\){S}*$").captures(line) {
            flush(&mut paragraph, &mut blocks);
            list = 0;
            blocks.push(Block::Picture { alt: js::trim(&picture[1]).to_string(), src: js::trim(&picture[2]).to_string() });
            i += 1;
            continue;
        }
        if js::trim(line).is_empty() {
            flush(&mut paragraph, &mut blocks);
            i += 1;
            continue;
        }
        if let Some(heading) = jre!(r"^{S}{0,3}(#{1,6}){S}+({.}*?){S}*#*{S}*$").captures(line) {
            flush(&mut paragraph, &mut blocks);
            list = 0;
            blocks.push(Block::Heading { level: heading[1].len(), text: heading[2].to_string() });
            i += 1;
            continue;
        }
        if jre!(r"^{S}*\\(newpage|pagebreak){S}*$").is_match(line) {
            flush(&mut paragraph, &mut blocks);
            list = 0;
            blocks.push(Block::Pagebreak);
            i += 1;
            continue;
        }
        if is_rule(line) && paragraph.is_empty() {
            list = 0;
            blocks.push(Block::Rule);
            i += 1;
            continue;
        }
        if js::trim_start(line).starts_with('|') && i + 1 < lines.len() && jre!(r"^{S}*\|?{S}*:?-{1,}:?{S}*(\|{S}*:?-{1,}:?{S}*)*\|?{S}*$").is_match(lines[i + 1]) && lines[i + 1].contains('-') {
            flush(&mut paragraph, &mut blocks);
            list = 0;
            let align = cells(lines[i + 1]).iter().map(|c| if c.starts_with(':') && c.ends_with(':') { "center" } else if c.ends_with(':') { "right" } else { "left" }).collect();
            let mut rows = vec![cells(line)];
            i += 2;
            while i < lines.len() && js::trim_start(lines[i]).starts_with('|') {
                rows.push(cells(lines[i]));
                i += 1;
            }
            blocks.push(Block::Table { rows, align });
            continue;
        }
        if let Some(item) = jre!(r"^({S}*)([-*+]|[0-9]+[.)]){S}+({.}*)$").captures(line) {
            flush(&mut paragraph, &mut blocks);
            if list == 0 {
                lists += 1;
                list = lists;
            }
            let indent = len16(&item[1].replace('\t', "    "));
            blocks.push(Block::Item { ordered: item[2].chars().any(|c| c.is_ascii_digit()), level: (indent / 2).min(2), text: item[3].to_string(), list });
            i += 1;
            continue;
        }
        if let Some(quote) = jre!(r"^{S}{0,3}>{S}?({.}*)$").captures(line) {
            flush(&mut paragraph, &mut blocks);
            list = 0;
            match blocks.last_mut() {
                Some(Block::Quote { text }) if !(i > 0 && blank(i - 1)) => {
                    text.push(' ');
                    text.push_str(&quote[1]);
                }
                _ => blocks.push(Block::Quote { text: quote[1].to_string() }),
            }
            i += 1;
            continue;
        }
        if paragraph.is_empty() && line.starts_with(js::is_space) && !(i > 0 && blank(i - 1))
            && let Some(Block::Item { text, .. }) = blocks.last_mut() {
                text.push(' ');
                text.push_str(js::trim(line));
                i += 1;
                continue;
            }
        if paragraph.is_empty() {
            list = 0;
        }
        paragraph.push(js::trim(line).to_string());
        i += 1;
    }
    flush(&mut paragraph, &mut blocks);
    blocks
}

fn word_runs(text: &str, links: &mut Vec<String>, bold: bool) -> String {
    let mut out = String::new();
    for s in spans(text, &Span { bold, ..Span::default() }) {
        let props = format!(
            "{}{}{}{}{}",
            if s.link.is_some() { "<w:rStyle w:val=\"Hyperlink\"/>" } else { "" },
            if s.code { "<w:rFonts w:ascii=\"Menlo\" w:hAnsi=\"Menlo\" w:cs=\"Menlo\"/>" } else { "" },
            if s.bold { "<w:b/>" } else { "" },
            if s.italic { "<w:i/>" } else { "" },
            if s.code { "<w:shd w:val=\"clear\" w:color=\"auto\" w:fill=\"F2F2F2\"/>" } else { "" }
        );
        let run = format!("<w:r>{}<w:t xml:space=\"preserve\">{}</w:t></w:r>", if props.is_empty() { String::new() } else { format!("<w:rPr>{props}</w:rPr>") }, esc(&s.text));
        match s.link.filter(|link| !link.is_empty()) {
            None => out.push_str(&run),
            Some(link) => {
                links.push(link);
                out.push_str(&format!("<w:hyperlink r:id=\"rIdLink{}\" w:history=\"1\">{run}</w:hyperlink>", links.len()));
            }
        }
    }
    out
}

fn word_paragraph(style: Option<&str>, inner: &str, extra: &str) -> String {
    let props = format!("{}{extra}", style.map(|s| format!("<w:pStyle w:val=\"{s}\"/>")).unwrap_or_default());
    format!("<w:p>{}{inner}</w:p>", if props.is_empty() { String::new() } else { format!("<w:pPr>{props}</w:pPr>") })
}

const TEXT_WIDTH: usize = 9026; // A4 less two 2.54 cm margins, in twentieths of a point

fn word_table(rows: &[Vec<String>], align: &[&str], links: &mut Vec<String>) -> String {
    let n = rows.iter().map(Vec::len).max().unwrap_or(0);
    let width = TEXT_WIDTH / n.max(1);
    let mut body = String::new();
    for (r, row) in rows.iter().enumerate() {
        let mut tcs = String::new();
        for c in 0..n {
            let align = align.get(c).copied().unwrap_or("left");
            let shade = if r == 0 { "<w:shd w:val=\"clear\" w:color=\"auto\" w:fill=\"D9E2F3\"/>" } else { "" };
            let jc = if align == "left" { String::new() } else { format!("<w:jc w:val=\"{align}\"/>") };
            let runs = word_runs(row.get(c).map_or("", String::as_str), links, r == 0);
            tcs.push_str(&format!("<w:tc><w:tcPr><w:tcW w:w=\"{width}\" w:type=\"dxa\"/>{shade}</w:tcPr>{}</w:tc>", word_paragraph(Some("TableText"), &runs, &jc)));
        }
        body.push_str(&format!("<w:tr>{}{tcs}</w:tr>", if r == 0 { "<w:trPr><w:tblHeader/></w:trPr>" } else { "" }));
    }
    format!(
        "<w:tbl><w:tblPr><w:tblStyle w:val=\"TableGrid\"/><w:tblW w:w=\"0\" w:type=\"auto\"/><w:tblLook w:val=\"04A0\" w:firstRow=\"1\" w:lastRow=\"0\" w:firstColumn=\"1\" w:lastColumn=\"0\" w:noHBand=\"0\" w:noVBand=\"1\"/></w:tblPr><w:tblGrid>{}</w:tblGrid>{body}</w:tbl>",
        format!("<w:gridCol w:w=\"{width}\"/>").repeat(n)
    )
}

fn word_styles() -> String {
    let headings: String = [32, 28, 24, 22, 22, 22]
        .iter()
        .enumerate()
        .map(|(i, size)| {
            format!(
                "<w:style w:type=\"paragraph\" w:styleId=\"Heading{n}\"><w:name w:val=\"heading {n}\"/><w:basedOn w:val=\"Normal\"/><w:next w:val=\"Normal\"/><w:uiPriority w:val=\"9\"/><w:qFormat/><w:pPr><w:keepNext/><w:keepLines/><w:spacing w:before=\"{before}\" w:after=\"120\"/><w:outlineLvl w:val=\"{i}\"/></w:pPr><w:rPr><w:b/><w:bCs/>{italic}<w:color w:val=\"{color}\"/><w:sz w:val=\"{size}\"/><w:szCs w:val=\"{size}\"/></w:rPr></w:style>",
                n = i + 1,
                before = if i < 2 { 360 } else { 240 },
                italic = if i >= 3 { "<w:i/>" } else { "" },
                color = if i == 0 { "1F3864" } else { "2F5496" }
            )
        })
        .collect();
    let borders: String = ["top", "left", "bottom", "right", "insideH", "insideV"].iter().map(|side| format!("<w:{side} w:val=\"single\" w:sz=\"4\" w:space=\"0\" w:color=\"BFBFBF\"/>")).collect();
    [
        XML,
        r#"<w:styles xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">"#,
        r#"<w:docDefaults><w:rPrDefault><w:rPr><w:rFonts w:ascii="Calibri" w:hAnsi="Calibri" w:eastAsia="Calibri" w:cs="Calibri"/><w:sz w:val="22"/><w:szCs w:val="22"/><w:lang w:val="el-GR" w:eastAsia="en-US" w:bidi="ar-SA"/></w:rPr></w:rPrDefault>"#,
        r#"<w:pPrDefault><w:pPr><w:spacing w:after="120" w:line="276" w:lineRule="auto"/></w:pPr></w:pPrDefault></w:docDefaults>"#,
        r#"<w:style w:type="paragraph" w:default="1" w:styleId="Normal"><w:name w:val="Normal"/><w:qFormat/></w:style>"#,
        r#"<w:style w:type="character" w:default="1" w:styleId="DefaultParagraphFont"><w:name w:val="Default Paragraph Font"/><w:uiPriority w:val="1"/><w:semiHidden/></w:style>"#,
        r#"<w:style w:type="table" w:default="1" w:styleId="TableNormal"><w:name w:val="Normal Table"/><w:semiHidden/><w:tblPr><w:tblInd w:w="0" w:type="dxa"/><w:tblCellMar><w:top w:w="0" w:type="dxa"/><w:left w:w="108" w:type="dxa"/><w:bottom w:w="0" w:type="dxa"/><w:right w:w="108" w:type="dxa"/></w:tblCellMar></w:tblPr></w:style>"#,
        r#"<w:style w:type="numbering" w:default="1" w:styleId="NoList"><w:name w:val="No List"/><w:semiHidden/></w:style>"#,
        r#"<w:style w:type="paragraph" w:styleId="Title"><w:name w:val="Title"/><w:basedOn w:val="Normal"/><w:next w:val="Normal"/><w:qFormat/><w:pPr><w:spacing w:after="240"/></w:pPr><w:rPr><w:color w:val="1F3864"/><w:sz w:val="48"/><w:szCs w:val="48"/></w:rPr></w:style>"#,
        &headings,
        r#"<w:style w:type="paragraph" w:styleId="ListParagraph"><w:name w:val="List Paragraph"/><w:basedOn w:val="Normal"/><w:uiPriority w:val="34"/><w:qFormat/><w:pPr><w:spacing w:after="60"/><w:ind w:left="720"/><w:contextualSpacing/></w:pPr></w:style>"#,
        r#"<w:style w:type="paragraph" w:styleId="Quote"><w:name w:val="Quote"/><w:basedOn w:val="Normal"/><w:next w:val="Normal"/><w:qFormat/><w:pPr><w:pBdr><w:left w:val="single" w:sz="18" w:space="8" w:color="A5A5A5"/></w:pBdr><w:ind w:left="567"/></w:pPr><w:rPr><w:i/><w:color w:val="595959"/></w:rPr></w:style>"#,
        r#"<w:style w:type="paragraph" w:styleId="Code"><w:name w:val="Code"/><w:basedOn w:val="Normal"/><w:qFormat/><w:pPr><w:shd w:val="clear" w:color="auto" w:fill="F2F2F2"/><w:spacing w:after="0" w:line="240" w:lineRule="auto"/></w:pPr><w:rPr><w:rFonts w:ascii="Menlo" w:hAnsi="Menlo" w:cs="Menlo"/><w:sz w:val="19"/><w:szCs w:val="19"/></w:rPr></w:style>"#,
        r#"<w:style w:type="paragraph" w:styleId="TableText"><w:name w:val="Table Text"/><w:basedOn w:val="Normal"/><w:qFormat/><w:pPr><w:spacing w:before="40" w:after="40" w:line="240" w:lineRule="auto"/></w:pPr></w:style>"#,
        r#"<w:style w:type="character" w:styleId="Hyperlink"><w:name w:val="Hyperlink"/><w:basedOn w:val="DefaultParagraphFont"/><w:uiPriority w:val="99"/><w:unhideWhenUsed/><w:rPr><w:color w:val="0563C1"/><w:u w:val="single"/></w:rPr></w:style>"#,
        r#"<w:style w:type="table" w:styleId="TableGrid"><w:name w:val="Table Grid"/><w:basedOn w:val="TableNormal"/><w:uiPriority w:val="39"/><w:tblPr><w:tblBorders>"#,
        &borders,
        "</w:tblBorders></w:tblPr></w:style></w:styles>",
    ]
    .concat()
}

/// Current Word (not "Compatibility Mode"), Greek as the language of the document.
fn word_settings() -> String {
    format!("{XML}<w:settings xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\"><w:defaultTabStop w:val=\"720\"/><w:characterSpacingControl w:val=\"doNotCompress\"/><w:compat><w:compatSetting w:name=\"compatibilityMode\" w:uri=\"http://schemas.microsoft.com/office/word\" w:val=\"15\"/></w:compat><w:themeFontLang w:val=\"el-GR\"/></w:settings>")
}

fn word_numbering(ordered: &[usize]) -> String {
    let level = |i: usize, format: &str, text: &str| {
        format!("<w:lvl w:ilvl=\"{i}\"><w:start w:val=\"1\"/><w:numFmt w:val=\"{format}\"/><w:lvlText w:val=\"{text}\"/><w:lvlJc w:val=\"left\"/><w:pPr><w:ind w:left=\"{}\" w:hanging=\"360\"/></w:pPr></w:lvl>", 720 * (i + 1))
    };
    let nums: String = ordered.iter().map(|id| format!("<w:num w:numId=\"{id}\"><w:abstractNumId w:val=\"1\"/><w:lvlOverride w:ilvl=\"0\"><w:startOverride w:val=\"1\"/></w:lvlOverride></w:num>")).collect();
    format!(
        "{XML}<w:numbering xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\"><w:abstractNum w:abstractNumId=\"0\"><w:multiLevelType w:val=\"hybridMultilevel\"/>{}{}{}</w:abstractNum><w:abstractNum w:abstractNumId=\"1\"><w:multiLevelType w:val=\"hybridMultilevel\"/>{}{}{}</w:abstractNum><w:num w:numId=\"1\"><w:abstractNumId w:val=\"0\"/></w:num>{nums}</w:numbering>",
        level(0, "bullet", "•"),
        level(1, "bullet", "◦"),
        level(2, "bullet", "▪"),
        level(0, "decimal", "%1."),
        level(1, "lowerLetter", "%2."),
        level(2, "lowerRoman", "%3.")
    )
}

/// What a document with drawings declares: Word's drawing, group and shape vocabularies.
const DRAWING_NS: &str = " xmlns:wp=\"http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing\" xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" xmlns:wpg=\"http://schemas.microsoft.com/office/word/2010/wordprocessingGroup\" xmlns:wps=\"http://schemas.microsoft.com/office/word/2010/wordprocessingShape\"";

/// The parts of a file, in the order they are written.
pub type Parts = Vec<(String, Vec<u8>)>;

fn text_part(name: impl Into<String>, text: String) -> (String, Vec<u8>) {
    (name.into(), text.into_bytes())
}

fn ct(part: impl Into<String>, kind: impl Into<String>) -> (String, String) {
    (part.into(), kind.into())
}

/// A Word document from Markdown: headings, paragraphs, bullet and numbered lists (three levels), quotes, code,
/// tables, rules, `\newpage`.
pub fn docx_parts(markdown: &str, title: &str, pictures: Pictures, empty: bool, now: &str) -> Made<Parts> {
    let blocks = markdown_blocks(markdown);
    if blocks.is_empty() && !empty {
        return wrong("The document is empty.");
    }
    let mut links: Vec<String> = Vec::new();
    let mut numbers: Vec<(usize, usize)> = Vec::new(); // list run → numId of its numbered items
    let mut body = String::new();
    let mut diagrams = 0;
    let mut media: Vec<Media> = Vec::new();
    let mut drawn = 0;
    for b in &blocks {
        match b {
            Block::Heading { level, text } => body.push_str(&word_paragraph(Some(&format!("Heading{level}")), &word_runs(text, &mut links, false), "")),
            Block::Paragraph { text } => body.push_str(&word_paragraph(None, &word_runs(text, &mut links, false), "")),
            Block::Item { ordered, level, text, list } => {
                let mut num_id = 1;
                if *ordered {
                    if !numbers.iter().any(|(run, _)| run == list) {
                        numbers.push((*list, numbers.len() + 2));
                    }
                    num_id = numbers.iter().find(|(run, _)| run == list).expect("just added").1;
                }
                body.push_str(&word_paragraph(Some("ListParagraph"), &word_runs(text, &mut links, false), &format!("<w:numPr><w:ilvl w:val=\"{level}\"/><w:numId w:val=\"{num_id}\"/></w:numPr>")));
            }
            Block::Quote { text } => body.push_str(&word_paragraph(Some("Quote"), &word_runs(text, &mut links, false), "")),
            Block::Code { text } => body.push_str(&word_paragraph(Some("Code"), &format!("<w:r><w:t xml:space=\"preserve\">{}</w:t></w:r>", esc(&text.replace('\t', "    "))), "")),
            Block::Diagram { json } => {
                diagrams += 1;
                let what = format!("Diagram {diagrams}");
                body.push_str(&diagram_paragraph(&diagram_spec(Some(&parse(json, &what)?), &what)?, diagrams));
            }
            Block::Picture { alt, src } => {
                let at = media_of(&mut media, src, pictures)?;
                let m = &media[at];
                // As wide as the text at most, and not taller than most of a page.
                let (cx, cy) = fit(&m.picture, 5731510.0, 7600000.0, false);
                let (cx, cy) = (number(cx), number(cy));
                drawn += 1;
                let id = 900000 + drawn;
                body.push_str(&format!(
                    "<w:p><w:pPr><w:spacing w:before=\"120\" w:after=\"120\"/><w:jc w:val=\"center\"/></w:pPr><w:r><w:drawing><wp:inline distT=\"0\" distB=\"0\" distL=\"0\" distR=\"0\"><wp:extent cx=\"{cx}\" cy=\"{cy}\"/><wp:effectExtent l=\"0\" t=\"0\" r=\"0\" b=\"0\"/><wp:docPr id=\"{id}\" name=\"Picture {drawn}\" descr=\"{alt}\"/><wp:cNvGraphicFramePr><a:graphicFrameLocks noChangeAspect=\"1\"/></wp:cNvGraphicFramePr><a:graphic><a:graphicData uri=\"http://schemas.openxmlformats.org/drawingml/2006/picture\"><pic:pic xmlns:pic=\"http://schemas.openxmlformats.org/drawingml/2006/picture\"><pic:nvPicPr><pic:cNvPr id=\"{id}\" name=\"{src}\" descr=\"{alt}\"/><pic:cNvPicPr><a:picLocks noChangeAspect=\"1\"/></pic:cNvPicPr></pic:nvPicPr><pic:blipFill>{blip}</pic:blipFill><pic:spPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"{cx}\" cy=\"{cy}\"/></a:xfrm><a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom></pic:spPr></pic:pic></a:graphicData></a:graphic></wp:inline></w:drawing></w:r></w:p>",
                    alt = esc(alt),
                    src = esc(src),
                    blip = blip(m)
                ));
            }
            Block::Table { rows, align } => body.push_str(&word_table(rows, align, &mut links)),
            Block::Rule => body.push_str(&word_paragraph(None, "", "<w:pBdr><w:bottom w:val=\"single\" w:sz=\"6\" w:space=\"1\" w:color=\"A5A5A5\"/></w:pBdr>")),
            Block::Pagebreak => body.push_str("<w:p><w:r><w:br w:type=\"page\"/></w:r></w:p>"),
        }
    }
    if blocks.is_empty() || matches!(blocks.last(), Some(Block::Table { .. })) {
        body.push_str("<w:p/>");
    }
    let document = format!(
        "{XML}<w:document xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\" xmlns:r=\"{REL}\"{}><w:body>{body}<w:sectPr><w:pgSz w:w=\"11906\" w:h=\"16838\"/><w:pgMar w:top=\"1440\" w:right=\"1440\" w:bottom=\"1440\" w:left=\"1440\" w:header=\"708\" w:footer=\"708\" w:gutter=\"0\"/></w:sectPr></w:body></w:document>",
        if diagrams > 0 || !media.is_empty() { DRAWING_NS } else { "" }
    );
    let first_heading = blocks.iter().find_map(|b| match b {
        Block::Heading { text, .. } => Some(text.replace(['*', '_', '`'], "")),
        _ => None,
    });
    let w = "application/vnd.openxmlformats-officedocument.wordprocessingml";
    let mut rels = vec![rel("rIdStyles", format!("{REL}/styles"), "styles.xml"), rel("rIdNumbering", format!("{REL}/numbering"), "numbering.xml"), rel("rIdSettings", format!("{REL}/settings"), "settings.xml")];
    rels.extend(links.iter().enumerate().map(|(i, url)| Rel { external: true, ..rel(format!("rIdLink{}", i + 1), format!("{REL}/hyperlink"), url.clone()) }));
    rels.extend(media_rels(&media.iter().collect::<Vec<_>>(), ""));
    let mut parts = vec![
        text_part(
            "[Content_Types].xml",
            content_types(&[ct("/word/document.xml", format!("{w}.document.main+xml")), ct("/word/styles.xml", format!("{w}.styles+xml")), ct("/word/numbering.xml", format!("{w}.numbering+xml")), ct("/word/settings.xml", format!("{w}.settings+xml")), core_type()], &media),
        ),
        text_part("_rels/.rels", relationships(&[rel("rId1", format!("{REL}/officeDocument"), "word/document.xml"), core_rel()])),
        text_part("word/document.xml", document),
        text_part("word/styles.xml", word_styles()),
        text_part("word/numbering.xml", word_numbering(&numbers.iter().map(|(_, id)| *id).collect::<Vec<_>>())),
        text_part("word/settings.xml", word_settings()),
        text_part("word/_rels/document.xml.rels", relationships(&rels)),
    ];
    parts.extend(media_parts(&media, "word/media"));
    parts.push(text_part("docProps/core.xml", core_properties(first_heading.as_deref().unwrap_or(title), now)));
    Ok(parts)
}

/* ---------- Excel, from JSON ---------- */

struct SheetSpec {
    name: String,
    rows: Vec<Vec<Value>>,
    header: bool,
    widths: Option<Vec<f64>>,
}

fn object<'a>(value: &'a Value, what: &str) -> Made<&'a Map<String, Value>> {
    match value.as_object() {
        Some(object) => Ok(object),
        None => wrong(format!("{what} must be a JSON object.")),
    }
}

/// The reason after the colon is this program's reader's, not JavaScript's.
fn parse(json: &str, what: &str) -> Made<Value> {
    serde_json::from_str(json).or_else(|error| wrong(format!("{what} is not valid JSON: {error}")))
}

fn sheet_specs(json: &str) -> Made<Vec<SheetSpec>> {
    let parsed = parse(json, "The workbook")?;
    let spec = object(&parsed, "The workbook")?;
    let Some(sheets) = spec.get("sheets").and_then(Value::as_array).filter(|sheets| !sheets.is_empty()) else { return wrong("The workbook needs \"sheets\": a list of {\"name\", \"rows\"}.") };
    let mut names: Vec<String> = Vec::new();
    let mut out = Vec::new();
    for (i, value) in sheets.iter().enumerate() {
        let s = object(value, &format!("Sheet {}", i + 1))?;
        let Some(name) = s.get("name").and_then(Value::as_str).filter(|name| !js::trim(name).is_empty()) else { return wrong(format!("Sheet {} needs a \"name\".", i + 1)) };
        if len16(name) > 31 || name.chars().any(|c| matches!(c, '\\' | '/' | '?' | '*' | '[' | ']' | ':')) || name.starts_with('\'') {
            return wrong(format!("The sheet name \"{name}\" cannot be used: at most 31 characters, none of \\ / ? * [ ] :."));
        }
        if names.contains(&name.to_lowercase()) {
            return wrong(format!("Two sheets are named \"{name}\"."));
        }
        names.push(name.to_lowercase());
        let Some(given) = s.get("rows").and_then(Value::as_array) else { return wrong(format!("Sheet \"{name}\" needs \"rows\": a list of rows, each a list of cells.")) };
        let mut rows = Vec::new();
        for (r, row) in given.iter().enumerate() {
            let Some(row) = row.as_array() else { return wrong(format!("Row {} of sheet \"{name}\" is not a list of cells.", r + 1)) };
            for (c, cell) in row.iter().enumerate() {
                if cell.is_array() || cell.is_object() {
                    return wrong(format!("Cell {}{} of sheet \"{name}\" must be text, a number, true/false or null.", column(c), r + 1));
                }
            }
            rows.push(row.clone());
        }
        let widths = match s.get("widths") {
            None => None,
            Some(widths) => match widths.as_array().map(|all| all.iter().map(|w| w.as_f64().filter(|w| *w > 0.0)).collect::<Option<Vec<f64>>>()) {
                Some(Some(widths)) => Some(widths),
                _ => return wrong(format!("\"widths\" of sheet \"{name}\" must be a list of positive numbers (characters).")),
            },
        };
        if s.get("header").is_some_and(|header| !header.is_boolean()) {
            return wrong(format!("\"header\" of sheet \"{name}\" must be true or false."));
        }
        out.push(SheetSpec { name: name.to_string(), rows, header: s.get("header") == Some(&Value::Bool(true)), widths });
    }
    Ok(out)
}

fn column(index: usize) -> String {
    let mut s = String::new();
    let mut n = index + 1;
    while n > 0 {
        s.insert(0, char::from(b'A' + ((n - 1) % 26) as u8));
        n = (n - 1) / 26;
    }
    s
}

/// Days from 1970-01-01 to a day of the calendar (any year, month 1 to 12).
fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let y = if month <= 2 { year - 1 } else { year };
    let era = y.div_euclid(400);
    let yoe = y.rem_euclid(400);
    let doy = (153 * (if month > 2 { month - 3 } else { month + 9 }) + 2) / 5 + day - 1;
    era * 146097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719468
}

/// "yyyy-mm-dd" as JavaScript's `Date.UTC` reads its three numbers, in days from 1899-12-30 (Excel's count): a
/// month or a day past its end rolls over, and a year below 100 is of the 1900s.
fn iso_day_serial(text: &str) -> Option<i64> {
    let m = jre!(r"^([0-9]{4})-([0-9]{2})-([0-9]{2})$").captures(text)?;
    let (year, month, day): (i64, i64, i64) = (m[1].parse().ok()?, m[2].parse().ok()?, m[3].parse().ok()?);
    let year = if year <= 99 { 1900 + year } else { year };
    let months = year * 12 + (month - 1);
    Some(days_from_civil(months.div_euclid(12), months.rem_euclid(12) + 1, 1) + (day - 1) - days_from_civil(1899, 12, 30))
}

fn excel_cell(reference: &str, value: &Value, header: bool) -> String {
    let head = if header { " s=\"1\"" } else { "" };
    match value {
        Value::Null => String::new(),
        Value::Number(n) => format!("<c r=\"{reference}\"{head}><v>{}</v></c>", number(n.as_f64().unwrap_or(0.0))),
        Value::Bool(on) => format!("<c r=\"{reference}\" t=\"b\"{head}><v>{}</v></c>", u8::from(*on)),
        Value::String(text) if text.is_empty() => String::new(),
        Value::String(text) => {
            if !header && text.starts_with('=') && len16(text) > 1 {
                return format!("<c r=\"{reference}\"><f>{}</f></c>", esc(&text[1..]));
            }
            if !header && let Some(serial) = iso_day_serial(text).filter(|serial| *serial > 60) {
                return format!("<c r=\"{reference}\" s=\"2\"><v>{serial}</v></c>");
            }
            let style = if header { " s=\"1\"" } else if text.contains('\n') { " s=\"3\"" } else { "" };
            format!("<c r=\"{reference}\" t=\"inlineStr\"{style}><is><t xml:space=\"preserve\">{}</t></is></c>", esc(text))
        }
        _ => String::new(),
    }
}

fn worksheet(sheet: &SheetSpec) -> String {
    let columns = sheet.rows.iter().map(Vec::len).max().unwrap_or(0);
    let mut cols = String::new();
    for c in 0..columns {
        let width = match sheet.widths.as_ref().and_then(|widths| widths.get(c)) {
            Some(width) => *width,
            None => {
                let longest = sheet
                    .rows
                    .iter()
                    .map(|row| match row.get(c) {
                        None | Some(Value::Null) => 0,
                        Some(Value::String(s)) if iso_day_serial(s).is_some() => 10,
                        Some(Value::String(s)) => s.split('\n').map(len16).max().unwrap_or(0),
                        Some(Value::Number(n)) => number(n.as_f64().unwrap_or(0.0)).len(),
                        Some(Value::Bool(on)) => if *on { 4 } else { 5 },
                        Some(_) => 0,
                    })
                    .max()
                    .unwrap_or(0);
                (longest + 2).clamp(8, 60) as f64
            }
        };
        cols.push_str(&format!("<col min=\"{n}\" max=\"{n}\" width=\"{}\" customWidth=\"1\"/>", number(width), n = c + 1));
    }
    let cols = if columns == 0 { String::new() } else { format!("<cols>{cols}</cols>") };
    let rows: String = sheet
        .rows
        .iter()
        .enumerate()
        .map(|(r, row)| format!("<row r=\"{}\">{}</row>", r + 1, row.iter().enumerate().map(|(c, v)| excel_cell(&format!("{}{}", column(c), r + 1), v, sheet.header && r == 0)).collect::<String>()))
        .collect();
    let frozen = if sheet.header && !sheet.rows.is_empty() { "<pane ySplit=\"1\" topLeftCell=\"A2\" activePane=\"bottomLeft\" state=\"frozen\"/>" } else { "" };
    format!("{XML}<worksheet xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\" xmlns:r=\"{REL}\"><sheetViews><sheetView workbookViewId=\"0\">{frozen}</sheetView></sheetViews><sheetFormatPr defaultRowHeight=\"15\"/>{cols}<sheetData>{rows}</sheetData></worksheet>")
}

fn excel_styles() -> String {
    [
        XML,
        r#"<styleSheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">"#,
        r#"<numFmts count="1"><numFmt numFmtId="164" formatCode="yyyy-mm-dd"/></numFmts>"#,
        r#"<fonts count="2"><font><sz val="11"/><name val="Calibri"/><family val="2"/></font><font><b/><sz val="11"/><name val="Calibri"/><family val="2"/></font></fonts>"#,
        r#"<fills count="3"><fill><patternFill patternType="none"/></fill><fill><patternFill patternType="gray125"/></fill><fill><patternFill patternType="solid"><fgColor rgb="FFD9E2F3"/><bgColor indexed="64"/></patternFill></fill></fills>"#,
        r#"<borders count="1"><border><left/><right/><top/><bottom/><diagonal/></border></borders>"#,
        r#"<cellStyleXfs count="1"><xf numFmtId="0" fontId="0" fillId="0" borderId="0"/></cellStyleXfs>"#,
        r#"<cellXfs count="4"><xf numFmtId="0" fontId="0" fillId="0" borderId="0" xfId="0"/>"#,
        r#"<xf numFmtId="0" fontId="1" fillId="2" borderId="0" xfId="0" applyFont="1" applyFill="1"/>"#,
        r#"<xf numFmtId="164" fontId="0" fillId="0" borderId="0" xfId="0" applyNumberFormat="1"/>"#,
        r#"<xf numFmtId="0" fontId="0" fillId="0" borderId="0" xfId="0" applyAlignment="1"><alignment vertical="top" wrapText="1"/></xf></cellXfs>"#,
        r#"<cellStyles count="1"><cellStyle name="Normal" xfId="0" builtinId="0"/></cellStyles></styleSheet>"#,
    ]
    .concat()
}

/// An Excel workbook from JSON: {"sheets": [{"name", "rows": [[cell, …], …], "header"?: true, "widths"?: [chars, …]}]}.
/// A cell is text, a number, true/false or null; text starting with "=" is a formula; "yyyy-mm-dd" is a date.
pub fn xlsx_parts(json: &str, title: &str, now: &str) -> Made<Parts> {
    let sheets = sheet_specs(json)?;
    let listed: String = sheets.iter().enumerate().map(|(i, s)| format!("<sheet name=\"{}\" sheetId=\"{n}\" r:id=\"rId{n}\"/>", esc(&s.name), n = i + 1)).collect();
    let workbook = format!("{XML}<workbook xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\" xmlns:r=\"{REL}\"><sheets>{listed}</sheets><calcPr calcId=\"0\" fullCalcOnLoad=\"1\"/></workbook>");
    let x = "application/vnd.openxmlformats-officedocument.spreadsheetml";
    let mut types = vec![ct("/xl/workbook.xml", format!("{x}.sheet.main+xml")), ct("/xl/styles.xml", format!("{x}.styles+xml"))];
    types.extend((0..sheets.len()).map(|i| ct(format!("/xl/worksheets/sheet{}.xml", i + 1), format!("{x}.worksheet+xml"))));
    types.push(core_type());
    let mut rels: Vec<Rel> = (0..sheets.len()).map(|i| rel(format!("rId{}", i + 1), format!("{REL}/worksheet"), format!("worksheets/sheet{}.xml", i + 1))).collect();
    rels.push(rel("rIdStyles", format!("{REL}/styles"), "styles.xml"));
    let mut parts = vec![
        text_part("[Content_Types].xml", content_types(&types, &[])),
        text_part("_rels/.rels", relationships(&[rel("rId1", format!("{REL}/officeDocument"), "xl/workbook.xml"), core_rel()])),
        text_part("xl/workbook.xml", workbook),
        text_part("xl/_rels/workbook.xml.rels", relationships(&rels)),
        text_part("xl/styles.xml", excel_styles()),
    ];
    parts.extend(sheets.iter().enumerate().map(|(i, s)| text_part(format!("xl/worksheets/sheet{}.xml", i + 1), worksheet(s))));
    parts.push(text_part("docProps/core.xml", core_properties(title, now)));
    Ok(parts)
}

/* ---------- PowerPoint, from JSON ---------- */

struct Bullet {
    text: String,
    level: usize,
}

struct SlideSpec {
    title_layout: bool,
    title: String,
    subtitle: Option<String>,
    bullets: Vec<Bullet>,
    notes: Option<String>,
    diagram: Option<DiagramSpec>,
    /// A picture of the node shown on the slide, by its name.
    image: Option<String>,
}

fn slide_specs(json: &str) -> Made<Vec<SlideSpec>> {
    let parsed = parse(json, "The presentation")?;
    let spec = object(&parsed, "The presentation")?;
    let Some(slides) = spec.get("slides").and_then(Value::as_array).filter(|slides| !slides.is_empty()) else { return wrong("The presentation needs \"slides\": a list of {\"title\", \"bullets\"}.") };
    let mut out = Vec::new();
    for (i, value) in slides.iter().enumerate() {
        let n = i + 1;
        let s = object(value, &format!("Slide {n}"))?;
        let present = |key: &str| s.get(key).filter(|v| !v.is_null());
        let title_layout = match present("layout").map(|layout| layout.as_str()) {
            None | Some(Some("content")) => false,
            Some(Some("title")) => true,
            _ => return wrong(format!("Slide {n}: \"layout\" is \"title\" or \"content\".")),
        };
        let Some(title) = s.get("title").and_then(Value::as_str) else { return wrong(format!("Slide {n} needs a \"title\".")) };
        for key in ["subtitle", "notes", "image"] {
            if present(key).is_some_and(|v| !v.is_string()) {
                return wrong(format!("Slide {n}: \"{key}\" must be text."));
            }
        }
        let text_of = |key: &str| present(key).and_then(Value::as_str).map(str::to_string);
        let bullets = match present("bullets") {
            None => Vec::new(),
            Some(bullets) => match bullets.as_array().map(|all| all.iter().map(Value::as_str).collect::<Option<Vec<&str>>>()) {
                Some(Some(bullets)) => bullets,
                _ => return wrong(format!("Slide {n}: \"bullets\" must be a list of texts.")),
            },
        };
        let diagram = match present("diagram") {
            None => None,
            Some(diagram) => Some(diagram_spec(Some(diagram), &format!("Slide {n}"))?),
        };
        if diagram.is_some() && title_layout {
            return wrong(format!("Slide {n}: a title slide holds no diagram; put it on a content slide."));
        }
        let image = text_of("image").filter(|image| !image.is_empty());
        if image.is_some() && title_layout {
            return wrong(format!("Slide {n}: a title slide holds no picture; put it on a content slide."));
        }
        if image.is_some() && diagram.is_some() {
            return wrong(format!("Slide {n}: a slide holds a \"diagram\" or an \"image\", not both."));
        }
        let bullets = bullets
            .iter()
            .map(|b| {
                let indent = b.replace('\t', "  ").chars().take_while(|c| js::is_space(*c)).map(char::len_utf16).sum::<usize>();
                Bullet { text: jre!(r"^[-*•]{S}+").replace(js::trim(b), "").into_owned(), level: (indent / 2).min(2) }
            })
            .collect();
        out.push(SlideSpec { title_layout, diagram, image, title: title.to_string(), subtitle: text_of("subtitle"), bullets, notes: text_of("notes") });
    }
    Ok(out)
}

fn p_ns() -> String {
    format!("xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" xmlns:r=\"{REL}\" xmlns:p=\"http://schemas.openxmlformats.org/presentationml/2006/main\"")
}

const GROUP: &str = "<p:nvGrpSpPr><p:cNvPr id=\"1\" name=\"\"/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr><p:grpSpPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"0\" cy=\"0\"/><a:chOff x=\"0\" y=\"0\"/><a:chExt cx=\"0\" cy=\"0\"/></a:xfrm></p:grpSpPr>";

fn xfrm(x: f64, y: f64, cx: f64, cy: f64) -> String {
    format!("<a:xfrm><a:off x=\"{}\" y=\"{}\"/><a:ext cx=\"{}\" cy=\"{}\"/></a:xfrm>", number(x), number(y), number(cx), number(cy))
}

fn placeholder(id: usize, name: &str, ph: &str, sp_pr: &str, body: &str, body_pr: Option<&str>, lst_style: Option<&str>) -> String {
    format!(
        "<p:sp><p:nvSpPr><p:cNvPr id=\"{id}\" name=\"{name}\"/><p:cNvSpPr><a:spLocks noGrp=\"1\"/></p:cNvSpPr><p:nvPr>{ph}</p:nvPr></p:nvSpPr><p:spPr>{sp_pr}</p:spPr><p:txBody>{}{}{body}</p:txBody></p:sp>",
        body_pr.unwrap_or("<a:bodyPr/>"),
        lst_style.unwrap_or("<a:lstStyle/>")
    )
}

const EMPTY_P: &str = "<a:p><a:endParaRPr lang=\"en-US\"/></a:p>";
const RECT: &str = "<a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom>";

fn slide_runs(text: &str) -> String {
    plain_spans(text)
        .iter()
        .map(|s| {
            let attrs = format!("{}{}", if s.bold { " b=\"1\"" } else { "" }, if s.italic { " i=\"1\"" } else { "" });
            let font = if s.code { "<a:latin typeface=\"Menlo\"/>" } else { "" };
            let shown = match s.link.as_deref().filter(|link| !link.is_empty()) {
                Some(link) => format!("{} ({link})", s.text),
                None => s.text.clone(),
            };
            format!("<a:r><a:rPr lang=\"el-GR\"{attrs} dirty=\"0\">{font}</a:rPr><a:t>{}</a:t></a:r>", esc(&shown))
        })
        .collect()
}

fn paragraphs(lines: &[(&str, usize)]) -> String {
    if lines.is_empty() {
        return EMPTY_P.to_string();
    }
    lines.iter().map(|(text, level)| format!("<a:p>{}{}</a:p>", if *level > 0 { format!("<a:pPr lvl=\"{level}\"/>") } else { String::new() }, slide_runs(text))).collect()
}

fn theme(name: &str) -> String {
    let accents: String = ["2F5496", "ED7D31", "A5A5A5", "FFC000", "5B9BD5", "70AD47"].iter().enumerate().map(|(i, c)| format!("<a:accent{n}><a:srgbClr val=\"{c}\"/></a:accent{n}>", n = i + 1)).collect();
    let fill = "<a:solidFill><a:schemeClr val=\"phClr\"/></a:solidFill>".repeat(3);
    let line = "<a:ln w=\"6350\" cap=\"flat\" cmpd=\"sng\" algn=\"ctr\"><a:solidFill><a:schemeClr val=\"phClr\"/></a:solidFill><a:prstDash val=\"solid\"/></a:ln>".repeat(3);
    let effect = "<a:effectStyle><a:effectLst/></a:effectStyle>".repeat(3);
    format!(
        "{XML}<a:theme xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" name=\"{name}\"><a:themeElements><a:clrScheme name=\"{name}\"><a:dk1><a:sysClr val=\"windowText\" lastClr=\"000000\"/></a:dk1><a:lt1><a:sysClr val=\"window\" lastClr=\"FFFFFF\"/></a:lt1><a:dk2><a:srgbClr val=\"1F3864\"/></a:dk2><a:lt2><a:srgbClr val=\"E7E6E6\"/></a:lt2>{accents}<a:hlink><a:srgbClr val=\"0563C1\"/></a:hlink><a:folHlink><a:srgbClr val=\"954F72\"/></a:folHlink></a:clrScheme><a:fontScheme name=\"{name}\"><a:majorFont><a:latin typeface=\"Calibri Light\"/><a:ea typeface=\"\"/><a:cs typeface=\"\"/></a:majorFont><a:minorFont><a:latin typeface=\"Calibri\"/><a:ea typeface=\"\"/><a:cs typeface=\"\"/></a:minorFont></a:fontScheme><a:fmtScheme name=\"{name}\"><a:fillStyleLst>{fill}</a:fillStyleLst><a:lnStyleLst>{line}</a:lnStyleLst><a:effectStyleLst>{effect}</a:effectStyleLst><a:bgFillStyleLst>{fill}</a:bgFillStyleLst></a:fmtScheme></a:themeElements><a:objectDefaults/><a:extraClrSchemeLst/></a:theme>"
    )
}

const CLR_MAP: &str = "<p:clrMap bg1=\"lt1\" tx1=\"dk1\" bg2=\"lt2\" tx2=\"dk2\" accent1=\"accent1\" accent2=\"accent2\" accent3=\"accent3\" accent4=\"accent4\" accent5=\"accent5\" accent6=\"accent6\" hlink=\"hlink\" folHlink=\"folHlink\"/>";
const BG: &str = "<p:bg><p:bgRef idx=\"1001\"><a:schemeClr val=\"bg1\"/></p:bgRef></p:bg>";
const W: u64 = 12192000;
const H: u64 = 6858000;

fn level(n: usize, mar_l: usize, size: usize, mark: &str) -> String {
    format!("<a:lvl{n}pPr marL=\"{mar_l}\" indent=\"-228600\" algn=\"l\"><a:lnSpc><a:spcPct val=\"90000\"/></a:lnSpc><a:spcBef><a:spcPts val=\"1000\"/></a:spcBef><a:buFont typeface=\"Arial\"/><a:buChar char=\"{mark}\"/><a:defRPr sz=\"{size}\"><a:solidFill><a:schemeClr val=\"tx1\"/></a:solidFill><a:latin typeface=\"+mn-lt\"/></a:defRPr></a:lvl{n}pPr>")
}

fn slide_master() -> String {
    format!(
        "{XML}<p:sldMaster {ns}><p:cSld>{BG}<p:spTree>{GROUP}{title}{text}</p:spTree></p:cSld>{CLR_MAP}<p:sldLayoutIdLst><p:sldLayoutId id=\"2147483649\" r:id=\"rId1\"/><p:sldLayoutId id=\"2147483650\" r:id=\"rId2\"/></p:sldLayoutIdLst><p:txStyles><p:titleStyle><a:lvl1pPr algn=\"l\"><a:lnSpc><a:spcPct val=\"90000\"/></a:lnSpc><a:spcBef><a:spcPct val=\"0\"/></a:spcBef><a:buNone/><a:defRPr sz=\"4000\"><a:solidFill><a:schemeClr val=\"tx2\"/></a:solidFill><a:latin typeface=\"+mj-lt\"/></a:defRPr></a:lvl1pPr></p:titleStyle><p:bodyStyle>{l1}{l2}{l3}</p:bodyStyle><p:otherStyle><a:defPPr><a:defRPr lang=\"en-US\"/></a:defPPr></p:otherStyle></p:txStyles></p:sldMaster>",
        ns = p_ns(),
        title = placeholder(2, "Title Placeholder 1", "<p:ph type=\"title\"/>", &format!("{}{RECT}", xfrm(838200.0, 365125.0, 10515600.0, 1325563.0)), EMPTY_P, Some("<a:bodyPr vert=\"horz\" lIns=\"91440\" tIns=\"45720\" rIns=\"91440\" bIns=\"45720\" rtlCol=\"0\" anchor=\"ctr\"><a:normAutofit/></a:bodyPr>"), None),
        text = placeholder(3, "Text Placeholder 2", "<p:ph type=\"body\" idx=\"1\"/>", &format!("{}{RECT}", xfrm(838200.0, 1825625.0, 10515600.0, 4351338.0)), EMPTY_P, Some("<a:bodyPr vert=\"horz\" lIns=\"91440\" tIns=\"45720\" rIns=\"91440\" bIns=\"45720\" rtlCol=\"0\"><a:normAutofit/></a:bodyPr>"), None),
        l1 = level(1, 228600, 2400, "•"),
        l2 = level(2, 685800, 2000, "–"),
        l3 = level(3, 1143000, 1800, "•")
    )
}

fn content_layout() -> String {
    format!(
        "{XML}<p:sldLayout {} type=\"obj\" preserve=\"1\"><p:cSld name=\"Title and Content\"><p:spTree>{GROUP}{}{}</p:spTree></p:cSld><p:clrMapOvr><a:masterClrMapping/></p:clrMapOvr></p:sldLayout>",
        p_ns(),
        placeholder(2, "Title 1", "<p:ph type=\"title\"/>", "", EMPTY_P, None, None),
        placeholder(3, "Content Placeholder 2", "<p:ph idx=\"1\"/>", "", EMPTY_P, None, None)
    )
}

fn title_layout() -> String {
    format!(
        "{XML}<p:sldLayout {} type=\"title\" preserve=\"1\"><p:cSld name=\"Title Slide\"><p:spTree>{GROUP}{}{}</p:spTree></p:cSld><p:clrMapOvr><a:masterClrMapping/></p:clrMapOvr></p:sldLayout>",
        p_ns(),
        placeholder(2, "Title 1", "<p:ph type=\"ctrTitle\"/>", &xfrm(1524000.0, 1122363.0, 9144000.0, 2387600.0), EMPTY_P, Some("<a:bodyPr anchor=\"b\"><a:normAutofit/></a:bodyPr>"), Some("<a:lstStyle><a:lvl1pPr algn=\"ctr\"><a:defRPr sz=\"5400\"/></a:lvl1pPr></a:lstStyle>")),
        placeholder(
            3,
            "Subtitle 2",
            "<p:ph type=\"subTitle\" idx=\"1\"/>",
            &xfrm(1524000.0, 3602038.0, 9144000.0, 1655762.0),
            EMPTY_P,
            Some("<a:bodyPr><a:normAutofit/></a:bodyPr>"),
            Some("<a:lstStyle><a:lvl1pPr marL=\"0\" indent=\"0\" algn=\"ctr\"><a:buNone/><a:defRPr sz=\"2400\"><a:solidFill><a:schemeClr val=\"tx2\"/></a:solidFill></a:defRPr></a:lvl1pPr></a:lstStyle>")
        )
    )
}

fn notes_master() -> String {
    format!(
        "{XML}<p:notesMaster {}><p:cSld>{BG}<p:spTree>{GROUP}<p:sp><p:nvSpPr><p:cNvPr id=\"2\" name=\"Slide Image Placeholder 1\"/><p:cNvSpPr><a:spLocks noGrp=\"1\" noRot=\"1\" noChangeAspect=\"1\"/></p:cNvSpPr><p:nvPr><p:ph type=\"sldImg\" idx=\"2\"/></p:nvPr></p:nvSpPr><p:spPr>{}{RECT}<a:noFill/><a:ln w=\"12700\"><a:solidFill><a:prstClr val=\"black\"/></a:solidFill></a:ln></p:spPr></p:sp>{}</p:spTree></p:cSld>{CLR_MAP}<p:notesStyle><a:lvl1pPr marL=\"0\" algn=\"l\"><a:defRPr sz=\"1200\"><a:solidFill><a:schemeClr val=\"tx1\"/></a:solidFill><a:latin typeface=\"+mn-lt\"/></a:defRPr></a:lvl1pPr></p:notesStyle></p:notesMaster>",
        p_ns(),
        xfrm(685800.0, 1143000.0, 5486400.0, 3086100.0),
        placeholder(3, "Notes Placeholder 2", "<p:ph type=\"body\" sz=\"quarter\" idx=\"3\"/>", &format!("{}{RECT}", xfrm(685800.0, 4400550.0, 5486400.0, 3600450.0)), EMPTY_P, None, None)
    )
}

/// Where a content slide's text and diagram go: the whole body, or the text on the left third when the slide
/// has both.
const BODY: (f64, f64, f64, f64) = (838200.0, 1825625.0, 10515600.0, 4351338.0);
const TEXT_SHARE: f64 = 0.34;

/// A picture as large as it goes in the area, in the middle of it.
fn slide_picture(m: &Media, x: f64, y: f64, w: f64, h: f64) -> String {
    let (cx, cy) = fit(&m.picture, w, h, true);
    format!(
        "<p:pic><p:nvPicPr><p:cNvPr id=\"9\" name=\"{}\"/><p:cNvPicPr><a:picLocks noChangeAspect=\"1\"/></p:cNvPicPr><p:nvPr/></p:nvPicPr><p:blipFill>{}</p:blipFill><p:spPr>{}{RECT}</p:spPr></p:pic>",
        esc(&m.name),
        blip(m),
        xfrm(round(x + (w - cx) / 2.0), round(y + (h - cy) / 2.0), cx, cy)
    )
}

fn slide_xml(s: &SlideSpec, picture: Option<&Media>) -> String {
    let title = [(s.title.as_str(), 0)];
    let bullets: Vec<(&str, usize)> = s.bullets.iter().map(|b| (b.text.as_str(), b.level)).collect();
    let (bx, by, bcx, bcy) = BODY;
    let shapes = if s.title_layout {
        let subtitle: Vec<(&str, usize)> = match s.subtitle.as_deref().filter(|t| !t.is_empty()) {
            Some(subtitle) => subtitle.split('\n').map(|t| (t, 0)).collect(),
            None => Vec::new(),
        };
        placeholder(2, "Title 1", "<p:ph type=\"ctrTitle\"/>", "", &paragraphs(&title), None, None) + &placeholder(3, "Subtitle 2", "<p:ph type=\"subTitle\" idx=\"1\"/>", "", &paragraphs(&subtitle), None, None)
    } else if s.diagram.is_some() || picture.is_some() {
        let text_width = if s.bullets.is_empty() { 0.0 } else { round(bcx * TEXT_SHARE) };
        let gap = if text_width > 0.0 { 180000.0 } else { 0.0 };
        let mut shapes = placeholder(2, "Title 1", "<p:ph type=\"title\"/>", "", &paragraphs(&title), None, None);
        if text_width > 0.0 {
            shapes.push_str(&placeholder(
                3,
                "Content Placeholder 2",
                "<p:ph idx=\"1\"/>",
                &xfrm(bx, by, text_width, bcy),
                &paragraphs(&bullets),
                Some("<a:bodyPr><a:normAutofit/></a:bodyPr>"),
                Some("<a:lstStyle><a:lvl1pPr><a:defRPr sz=\"1800\"/></a:lvl1pPr><a:lvl2pPr><a:defRPr sz=\"1600\"/></a:lvl2pPr><a:lvl3pPr><a:defRPr sz=\"1400\"/></a:lvl3pPr></a:lstStyle>"),
            ));
        }
        if let Some(diagram) = &s.diagram {
            shapes.push_str(&diagram_shapes(diagram, (bx + text_width + gap, by - 150000.0, bcx - text_width - gap, bcy + 300000.0), 10));
        }
        if let Some(picture) = picture {
            shapes.push_str(&slide_picture(picture, bx + text_width + gap, by - 250000.0, bcx - text_width - gap, bcy + 500000.0));
        }
        shapes
    } else {
        placeholder(2, "Title 1", "<p:ph type=\"title\"/>", "", &paragraphs(&title), None, None) + &placeholder(3, "Content Placeholder 2", "<p:ph idx=\"1\"/>", "", &paragraphs(&bullets), None, None)
    };
    format!("{XML}<p:sld {}><p:cSld><p:spTree>{GROUP}{shapes}</p:spTree></p:cSld><p:clrMapOvr><a:masterClrMapping/></p:clrMapOvr></p:sld>", p_ns())
}

fn notes_xml(notes: &str) -> String {
    let lines: Vec<(&str, usize)> = notes.split('\n').map(|t| (t, 0)).collect();
    format!(
        "{XML}<p:notes {}><p:cSld><p:spTree>{GROUP}<p:sp><p:nvSpPr><p:cNvPr id=\"2\" name=\"Slide Image Placeholder 1\"/><p:cNvSpPr><a:spLocks noGrp=\"1\" noRot=\"1\" noChangeAspect=\"1\"/></p:cNvSpPr><p:nvPr><p:ph type=\"sldImg\"/></p:nvPr></p:nvSpPr><p:spPr/></p:sp>{}</p:spTree></p:cSld><p:clrMapOvr><a:masterClrMapping/></p:clrMapOvr></p:notes>",
        p_ns(),
        placeholder(3, "Notes Placeholder 2", "<p:ph type=\"body\" idx=\"1\"/>", "", &paragraphs(&lines), None, None)
    )
}

/// A PowerPoint presentation (16:9) from JSON: {"slides": [{"title", "bullets"?: [text, …], "notes"?, "layout"?:
/// "title"|"content", "subtitle"?, "diagram"?, "image"?}]}. A slide's "diagram" is drawn with PowerPoint's shapes
/// (`office_diagram`); with bullets too, the text keeps the left third. A bullet indented by two spaces per level
/// goes one level down (three levels).
pub fn pptx_parts(json: &str, title: &str, pictures: Pictures, now: &str) -> Made<Parts> {
    let slides = slide_specs(json)?;
    let mut media: Vec<Media> = Vec::new();
    let mut shown: Vec<Option<usize>> = Vec::new();
    for s in &slides {
        shown.push(match &s.image {
            Some(image) => Some(media_of(&mut media, image, pictures)?),
            None => None,
        });
    }
    let p = "application/vnd.openxmlformats-officedocument.presentationml";
    let theme_type = "application/vnd.openxmlformats-officedocument.theme+xml";
    let has_notes = |s: &SlideSpec| s.notes.as_deref().is_some_and(|notes| !notes.is_empty());
    let with_notes: Vec<usize> = slides.iter().enumerate().filter(|(_, s)| has_notes(s)).map(|(i, _)| i + 1).collect();
    let ns = p_ns();
    let presentation = format!(
        "{XML}<p:presentation {ns} saveSubsetFonts=\"1\"><p:sldMasterIdLst><p:sldMasterId id=\"2147483648\" r:id=\"rIdMaster\"/></p:sldMasterIdLst>{}<p:sldIdLst>{}</p:sldIdLst><p:sldSz cx=\"{W}\" cy=\"{H}\"/><p:notesSz cx=\"6858000\" cy=\"9144000\"/></p:presentation>",
        if with_notes.is_empty() { "" } else { "<p:notesMasterIdLst><p:notesMasterId r:id=\"rIdNotesMaster\"/></p:notesMasterIdLst>" },
        (0..slides.len()).map(|i| format!("<p:sldId id=\"{}\" r:id=\"rIdSlide{}\"/>", 256 + i, i + 1)).collect::<String>()
    );
    let mut types = vec![
        ct("/ppt/presentation.xml", format!("{p}.presentation.main+xml")),
        ct("/ppt/presProps.xml", format!("{p}.presProps+xml")),
        ct("/ppt/viewProps.xml", format!("{p}.viewProps+xml")),
        ct("/ppt/tableStyles.xml", format!("{p}.tableStyles+xml")),
        ct("/ppt/slideMasters/slideMaster1.xml", format!("{p}.slideMaster+xml")),
        ct("/ppt/slideLayouts/slideLayout1.xml", format!("{p}.slideLayout+xml")),
        ct("/ppt/slideLayouts/slideLayout2.xml", format!("{p}.slideLayout+xml")),
        ct("/ppt/theme/theme1.xml", theme_type),
    ];
    if !with_notes.is_empty() {
        types.push(ct("/ppt/notesMasters/notesMaster1.xml", format!("{p}.notesMaster+xml")));
        types.push(ct("/ppt/theme/theme2.xml", theme_type));
    }
    types.extend((0..slides.len()).map(|i| ct(format!("/ppt/slides/slide{}.xml", i + 1), format!("{p}.slide+xml"))));
    types.extend(with_notes.iter().map(|n| ct(format!("/ppt/notesSlides/notesSlide{n}.xml"), format!("{p}.notesSlide+xml"))));
    types.push(core_type());
    let mut top = vec![rel("rIdMaster", format!("{REL}/slideMaster"), "slideMasters/slideMaster1.xml")];
    top.extend((0..slides.len()).map(|i| rel(format!("rIdSlide{}", i + 1), format!("{REL}/slide"), format!("slides/slide{}.xml", i + 1))));
    if !with_notes.is_empty() {
        top.push(rel("rIdNotesMaster", format!("{REL}/notesMaster"), "notesMasters/notesMaster1.xml"));
    }
    top.extend([rel("rIdTheme", format!("{REL}/theme"), "theme/theme1.xml"), rel("rIdPresProps", format!("{REL}/presProps"), "presProps.xml"), rel("rIdViewProps", format!("{REL}/viewProps"), "viewProps.xml"), rel("rIdTableStyles", format!("{REL}/tableStyles"), "tableStyles.xml")]);
    let mut parts = vec![
        text_part("[Content_Types].xml", content_types(&types, &media)),
        text_part("_rels/.rels", relationships(&[rel("rId1", format!("{REL}/officeDocument"), "ppt/presentation.xml"), core_rel()])),
        text_part("ppt/presentation.xml", presentation),
        text_part("ppt/_rels/presentation.xml.rels", relationships(&top)),
        text_part("ppt/presProps.xml", format!("{XML}<p:presentationPr {ns}/>")),
        text_part("ppt/viewProps.xml", format!("{XML}<p:viewPr {ns}><p:normalViewPr><p:restoredLeft sz=\"15620\"/><p:restoredTop sz=\"94660\"/></p:normalViewPr><p:gridSpacing cx=\"76200\" cy=\"76200\"/></p:viewPr>")),
        text_part("ppt/tableStyles.xml", format!("{XML}<a:tblStyleLst xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" def=\"{{5C22544A-7EE6-4342-B048-85BDC9FD1C3A}}\"/>")),
        text_part("ppt/theme/theme1.xml", theme(THEME_NAME)),
        text_part("ppt/slideMasters/slideMaster1.xml", slide_master()),
        text_part(
            "ppt/slideMasters/_rels/slideMaster1.xml.rels",
            relationships(&[rel("rId1", format!("{REL}/slideLayout"), "../slideLayouts/slideLayout1.xml"), rel("rId2", format!("{REL}/slideLayout"), "../slideLayouts/slideLayout2.xml"), rel("rId3", format!("{REL}/theme"), "../theme/theme1.xml")]),
        ),
        text_part("ppt/slideLayouts/slideLayout1.xml", content_layout()),
        text_part("ppt/slideLayouts/slideLayout2.xml", title_layout()),
    ];
    for n in [1, 2] {
        parts.push(text_part(format!("ppt/slideLayouts/_rels/slideLayout{n}.xml.rels"), relationships(&[rel("rId1", format!("{REL}/slideMaster"), "../slideMasters/slideMaster1.xml")])));
    }
    for (i, s) in slides.iter().enumerate() {
        let n = i + 1;
        let picture = shown[i].map(|at| &media[at]);
        parts.push(text_part(format!("ppt/slides/slide{n}.xml"), slide_xml(s, picture)));
        let mut rels = vec![rel("rId1", format!("{REL}/slideLayout"), format!("../slideLayouts/slideLayout{}.xml", if s.title_layout { 2 } else { 1 }))];
        if has_notes(s) {
            rels.push(rel("rId2", format!("{REL}/notesSlide"), format!("../notesSlides/notesSlide{n}.xml")));
        }
        if let Some(picture) = picture {
            rels.extend(media_rels(&[picture], "../"));
        }
        parts.push(text_part(format!("ppt/slides/_rels/slide{n}.xml.rels"), relationships(&rels)));
        if let Some(notes) = s.notes.as_deref().filter(|notes| !notes.is_empty()) {
            parts.push(text_part(format!("ppt/notesSlides/notesSlide{n}.xml"), notes_xml(notes)));
            parts.push(text_part(format!("ppt/notesSlides/_rels/notesSlide{n}.xml.rels"), relationships(&[rel("rId1", format!("{REL}/notesMaster"), "../notesMasters/notesMaster1.xml"), rel("rId2", format!("{REL}/slide"), format!("../slides/slide{n}.xml"))])));
        }
    }
    if !with_notes.is_empty() {
        parts.push(text_part("ppt/notesMasters/notesMaster1.xml", notes_master()));
        parts.push(text_part("ppt/notesMasters/_rels/notesMaster1.xml.rels", relationships(&[rel("rId1", format!("{REL}/theme"), "../theme/theme2.xml")])));
        parts.push(text_part("ppt/theme/theme2.xml", theme(&format!("{THEME_NAME} Notes"))));
    }
    parts.extend(media_parts(&media, "ppt/media"));
    let first = slides[0].title.as_str();
    parts.push(text_part("docProps/core.xml", core_properties(if first.is_empty() { title } else { first }, now)));
    Ok(parts)
}

/// "docx", "xlsx" or "pptx" by the name's ending; none for another name.
pub fn office_format(name: &str) -> Option<&'static str> {
    let lower = name.to_ascii_lowercase();
    ["docx", "xlsx", "pptx"].into_iter().find(|format| lower.ends_with(&format!(".{format}")))
}

/// The parts of an empty file of the format, for the user to fill in its own application: a Word document with
/// one empty paragraph, a workbook with one empty sheet, a presentation with one title slide whose places are
/// empty.
pub fn empty_office_parts(format: &str, title: &str, now: &str) -> Made<Parts> {
    match format {
        "docx" => docx_parts("", title, &no_pictures, true, now),
        "xlsx" => xlsx_parts("{\"sheets\":[{\"name\":\"Sheet1\",\"rows\":[]}]}", title, now),
        _ => pptx_parts("{\"slides\":[{\"layout\":\"title\",\"title\":\"\"}]}", title, &no_pictures, now),
    }
}

pub fn office_parts(format: &str, source: &str, title: &str, pictures: Pictures, now: &str) -> Made<Parts> {
    match format {
        "docx" => docx_parts(source, title, pictures, false, now),
        "xlsx" => xlsx_parts(source, title, now),
        _ => pptx_parts(source, title, pictures, now),
    }
}

/// The parts as one file.
pub fn pack(parts: &Parts) -> Vec<u8> {
    write_zip(&parts.iter().map(|(name, data)| ZipFile { name, data, modified: None }).collect::<Vec<_>>())
}
