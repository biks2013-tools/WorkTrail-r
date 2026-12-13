//! Port of src/lib/ooxml-read.ts — text out of Word, Excel and PowerPoint files (.docx, .xlsx, .pptx), read
//! straight from their XML parts, with upstream's own patterns. Two of them look ahead, which the `regex` crate
//! does not do: `sheet_xml` takes the letter it looks at and puts it back, and the shape that holds a slide's
//! number is found by hand (`without_slide_number`).

use crate::zip::ZipArchive;
use regex::{Captures, Regex};
use std::sync::OnceLock;

/// A pattern compiled once. `\s` is JavaScript's in what XML allows between attributes (space, tab, new line).
macro_rules! re {
    ($pattern:expr) => {{
        static RE: OnceLock<Regex> = OnceLock::new();
        RE.get_or_init(|| Regex::new($pattern).expect("the pattern is valid"))
    }};
}

fn is_js_space(c: char) -> bool {
    matches!(c, '\u{9}'..='\u{d}' | ' ' | '\u{a0}' | '\u{1680}' | '\u{2000}'..='\u{200a}' | '\u{2028}' | '\u{2029}' | '\u{202f}' | '\u{205f}' | '\u{3000}' | '\u{feff}')
}

fn js_trim(text: &str) -> &str {
    text.trim_matches(is_js_space)
}

/// The character of a code point; one that cannot stand alone in text (half of a pair) or is out of range
/// becomes U+FFFD.
fn code_point(value: Option<u32>) -> String {
    value.and_then(char::from_u32).unwrap_or('\u{fffd}').to_string()
}

pub fn decode_xml(s: &str) -> String {
    let s = re!(r"&#x([0-9a-fA-F]+);").replace_all(s, |c: &Captures| code_point(u32::from_str_radix(&c[1], 16).ok()));
    let s = re!(r"&#([0-9]+);").replace_all(&s, |c: &Captures| code_point(c[1].parse().ok()));
    s.replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&apos;", "'").replace("&amp;", "&")
}

fn attr_of(tag: &str, name: &str) -> Option<String> {
    let pattern = Regex::new(&format!("(?:^|\\s){}=\"([^\"]*)\"", regex::escape(name))).expect("the pattern is valid");
    pattern.captures(tag).map(|c| decode_xml(&c[1]))
}

// The paths inside an archive, as `node:path`'s `posix`.

fn dirname(path: &str) -> &str {
    match path.rfind('/') {
        Some(0) => "/",
        Some(at) => &path[..at],
        None => ".",
    }
}

fn basename(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

fn normalize(path: &str) -> String {
    let absolute = path.starts_with('/');
    let mut parts: Vec<&str> = Vec::new();
    for part in path.split('/') {
        match part {
            "" | "." => {}
            ".." if parts.last().is_some_and(|last| *last != "..") => {
                parts.pop();
            }
            ".." if absolute => {}
            other => parts.push(other),
        }
    }
    let joined = parts.join("/");
    match (absolute, joined.is_empty()) {
        (true, _) => format!("/{joined}"),
        (false, true) => ".".to_string(),
        (false, false) => joined,
    }
}

struct Relationship {
    id: String,
    target: String,
    kind: String,
}

/// Relationship id → target path, resolved against the part that owns the .rels file.
fn relationships(zip: &ZipArchive, part: &str) -> Result<Vec<Relationship>, String> {
    let rels = normalize(&format!("{}/_rels/{}.rels", dirname(part), basename(part)));
    let mut out: Vec<Relationship> = Vec::new();
    if !zip.has(&rels) {
        return Ok(out);
    }
    for m in re!(r"<Relationship\s[^>]*>").find_iter(&zip.text(&rels)?) {
        let (Some(id), Some(target)) = (attr_of(m.as_str(), "Id"), attr_of(m.as_str(), "Target")) else { continue };
        if id.is_empty() || target.is_empty() || attr_of(m.as_str(), "TargetMode").as_deref() == Some("External") {
            continue;
        }
        let resolved = match target.strip_prefix('/') {
            Some(rest) => rest.to_string(),
            None => normalize(&format!("{}/{target}", dirname(part))),
        };
        let relationship = Relationship { target: resolved, kind: attr_of(m.as_str(), "Type").unwrap_or_default(), id };
        match out.iter().position(|r| r.id == relationship.id) {
            Some(at) => out[at] = relationship,
            None => out.push(relationship),
        }
    }
    Ok(out)
}

fn target_of(rels: &[Relationship], id: Option<String>) -> Option<&str> {
    let id = id?;
    rels.iter().find(|r| r.id == id).map(|r| r.target.as_str()).filter(|t| !t.is_empty())
}

/* ---------- Word ---------- */

fn word_paragraph(xml: &str) -> String {
    let mut text = String::new();
    for m in re!(r"<w:t(?:\s[^>]*)?>([^<]*)</w:t>|<w:tab/>|<w:br(?:\s[^>]*)?/>|<w:cr/>").captures_iter(xml) {
        match m.get(1) {
            Some(inner) => text.push_str(&decode_xml(inner.as_str())),
            None => text.push(if m[0].starts_with("<w:tab") { '\t' } else { '\n' }),
        }
    }
    text
}

/// Style id → heading level. Style ids are localised; the style's name is always "heading N".
fn heading_styles(zip: &ZipArchive) -> Result<Vec<(String, usize)>, String> {
    let mut out: Vec<(String, usize)> = Vec::new();
    if !zip.has("word/styles.xml") {
        return Ok(out);
    }
    for m in re!(r"(?s)<w:style\s[^>]*>.*?</w:style>").find_iter(&zip.text("word/styles.xml")?) {
        let Some(id) = re!("w:styleId=\"([^\"]+)\"").captures(m.as_str()).map(|c| c[1].to_string()) else { continue };
        let name = re!("<w:name\\s+w:val=\"([^\"]+)\"").captures(m.as_str()).map(|c| c[1].to_lowercase()).unwrap_or_default();
        let level = match re!(r"^heading ([1-6])$").captures(&name) {
            Some(c) => c[1].parse().ok(),
            None if name == "title" => Some(1),
            None => None,
        };
        if let Some(level) = level {
            out.retain(|(known, _)| *known != id);
            out.push((id, level));
        }
    }
    Ok(out)
}

fn word_block(xml: &str, headings: &[(String, usize)]) -> String {
    let paragraph = word_paragraph(xml);
    let text = js_trim(&paragraph);
    if text.is_empty() {
        return String::new();
    }
    let style = re!("<w:pStyle\\s+w:val=\"([^\"]+)\"").captures(xml).map(|c| c[1].to_string()).unwrap_or_default();
    if let Some((_, level)) = headings.iter().find(|(id, _)| *id == style) {
        return format!("{} {text}", "#".repeat(*level));
    }
    if xml.contains("<w:numPr>") { format!("- {text}") } else { text.to_string() }
}

pub fn read_docx(zip: &ZipArchive) -> Result<String, String> {
    let xml = zip.text("word/document.xml")?;
    let body = re!(r"(?s)<w:body>(.*)</w:body>").captures(&xml).map(|c| c.get(1).map(|m| m.as_str()).unwrap_or("")).unwrap_or(&xml);
    let headings = heading_styles(zip)?;
    let mut out: Vec<String> = Vec::new();
    // Top-level blocks in order: tables (rendered as rows of cells) and paragraphs.
    for m in re!(r"(?s)<w:tbl>.*?</w:tbl>|<w:p(?:\s[^>]*)?>.*?</w:p>").find_iter(body) {
        let block = m.as_str();
        if block.starts_with("<w:tbl>") {
            for row in re!(r"(?s)<w:tr(?:\s[^>]*)?>.*?</w:tr>").find_iter(block) {
                let cells: Vec<String> = re!(r"(?s)<w:tc>.*?</w:tc>")
                    .find_iter(row.as_str())
                    .map(|cell| {
                        let paragraphs = re!(r"(?s)<w:p(?:\s[^>]*)?>.*?</w:p>").find_iter(cell.as_str());
                        paragraphs.map(|p| js_trim(&word_paragraph(p.as_str())).to_string()).filter(|p| !p.is_empty()).collect::<Vec<_>>().join(" / ")
                    })
                    .collect();
                out.push(format!("| {} |", cells.join(" | ")));
            }
            out.push(String::new());
        } else {
            let line = word_block(block, &headings);
            if !line.is_empty() {
                out.push(line);
            }
        }
    }
    Ok(js_trim(&re!(r"\n{3,}").replace_all(&out.join("\n"), "\n\n")).to_string())
}

/* ---------- Excel ---------- */

fn column_number(reference: &str) -> usize {
    let letters: String = reference.chars().take_while(char::is_ascii_uppercase).collect();
    let letters = if letters.is_empty() { "A".to_string() } else { letters };
    letters.bytes().fold(0usize, |n, ch| n.saturating_mul(26).saturating_add(usize::from(ch - 64)))
}

/// JavaScript's `Number(text)` for the numbers an XML attribute or value holds; what is not one is NaN.
fn number(text: &str) -> f64 {
    let text = js_trim(text);
    if text.is_empty() {
        return 0.0;
    }
    if text.chars().all(|c| c.is_ascii_digit() || "+-.eE".contains(c)) { text.parse().unwrap_or(f64::NAN) } else { f64::NAN }
}

/// Which cell styles (cellXfs positions) show a date or time.
fn date_styles(zip: &ZipArchive) -> Result<Vec<usize>, String> {
    let mut out = Vec::new();
    if !zip.has("xl/styles.xml") {
        return Ok(out);
    }
    let xml = sheet_xml(zip, "xl/styles.xml")?;
    let mut custom: Vec<(f64, String)> = Vec::new();
    for m in re!(r"<numFmt\s[^>]*>").find_iter(&xml) {
        let id = attr_of(m.as_str(), "numFmtId").map(|v| number(&v)).unwrap_or(f64::NAN);
        custom.retain(|(known, _)| *known != id);
        custom.push((id, attr_of(m.as_str(), "formatCode").unwrap_or_default()));
    }
    let xfs = re!(r"(?s)<cellXfs[^>]*>(.*?)</cellXfs>").captures(&xml).map(|c| c[1].to_string()).unwrap_or_default();
    for (i, m) in re!(r"<xf\s[^>]*>").find_iter(&xfs).enumerate() {
        let id = number(&attr_of(m.as_str(), "numFmtId").unwrap_or_else(|| "0".to_string()));
        let code = custom.iter().find(|(known, _)| *known == id).map(|(_, code)| code.as_str());
        let builtin_date = (14.0..=22.0).contains(&id) || (45.0..=47.0).contains(&id);
        let custom_date = code.is_some_and(|code| re!(r"(?i)[dmyhs]").is_match(&re!(r#""[^"]*"|\[[^\]]*\]|\\."#).replace_all(code, "")));
        if builtin_date || custom_date {
            out.push(i);
        }
    }
    Ok(out)
}

/// An Excel serial day number as an ISO date (with the time when it has one).
pub fn excel_date(serial: f64) -> Result<String, String> {
    // `Math.round`: halves go up.
    let ms = ((serial - 25569.0) * 86400.0 * 1000.0 + 0.5).floor();
    if !ms.is_finite() || ms.abs() > 8.64e15 {
        return Err("Invalid time value".to_string());
    }
    let ms = ms as i64;
    let (days, of_day) = (ms.div_euclid(86_400_000), ms.rem_euclid(86_400_000));
    // The date of a day number counted from 1970-01-01 (the civil calendar, as JavaScript's dates).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let (day, month) = (doy - (153 * mp + 2) / 5 + 1, if mp < 10 { mp + 3 } else { mp - 9 });
    let year = yoe + era * 400 + i64::from(month <= 2);
    let date = if (0..=9999).contains(&year) { format!("{year:04}-{month:02}-{day:02}") } else { format!("{}{:06}-{month:02}-{day:02}", if year < 0 { '-' } else { '+' }, year.abs()) };
    if serial % 1.0 == 0.0 {
        return Ok(date);
    }
    let seconds = of_day / 1000;
    Ok(format!("{date} {:02}:{:02}:{:02}", seconds / 3600, seconds / 60 % 60, seconds % 60))
}

pub struct SheetText {
    pub name: String,
    pub rows: usize,
    pub text: String,
}

/// A SpreadsheetML part with element prefixes removed. Excel writes the main namespace unprefixed, but the Open
/// XML SDK and many reporting tools write `<x:row>`, `<x:c>`; without this such a workbook would read as empty.
fn sheet_xml(zip: &ZipArchive, part: &str) -> Result<String, String> {
    // Upstream looks ahead for the letter after the colon; here it is taken and put back.
    Ok(re!(r"<(/?)[A-Za-z][A-Za-z0-9]*:([A-Za-z])").replace_all(&zip.text(part)?, "<$1$2").into_owned())
}

fn texts(inner: &str) -> String {
    re!(r"<t(?:\s[^>]*)?>([^<]*)</t>").captures_iter(inner).map(|t| decode_xml(&t[1])).collect()
}

pub fn read_xlsx(zip: &ZipArchive, max_rows_per_sheet: usize) -> Result<Vec<SheetText>, String> {
    let mut shared: Vec<String> = Vec::new();
    if zip.has("xl/sharedStrings.xml") {
        for si in re!(r"(?s)<si>(.*?)</si>|<si/>").captures_iter(&sheet_xml(zip, "xl/sharedStrings.xml")?) {
            let inner = re!(r"(?s)<rPh.*?</rPh>").replace_all(si.get(1).map(|m| m.as_str()).unwrap_or(""), "");
            shared.push(texts(&inner));
        }
    }
    let dates = date_styles(zip)?;
    let rels = relationships(zip, "xl/workbook.xml")?;
    let mut sheets = Vec::new();
    for m in re!(r"<sheet\s[^>]*>").find_iter(&sheet_xml(zip, "xl/workbook.xml")?) {
        let name = attr_of(m.as_str(), "name").unwrap_or_default();
        let Some(target) = target_of(&rels, attr_of(m.as_str(), "r:id")).filter(|t| zip.has(t)) else { continue };
        let xml = sheet_xml(zip, target)?;
        let mut lines: Vec<String> = Vec::new();
        let mut row_count = 0;
        for row in re!(r"(?s)<row(?:\s[^>]*)?>(.*?)</row>").captures_iter(&xml) {
            row_count += 1;
            if lines.len() >= max_rows_per_sheet {
                continue;
            }
            let mut cells: Vec<String> = Vec::new();
            for c in re!(r"(?s)<c(\s[^>]*?)?(?:/>|>(.*?)</c>)").captures_iter(&row[1]) {
                let tag = c.get(1).map(|m| m.as_str()).unwrap_or("");
                let inner = c.get(2).map(|m| m.as_str()).unwrap_or("");
                let col = column_number(&attr_of(tag, "r").unwrap_or_default());
                let kind = attr_of(tag, "t");
                let v = re!(r"<v(?:\s[^>]*)?>([^<]*)</v>").captures(inner).map(|c| c[1].to_string());
                let mut value = String::new();
                match (kind.as_deref(), &v) {
                    (Some("s"), _) => {
                        let index = v.as_deref().map(number).unwrap_or(f64::NAN);
                        if index >= 0.0 && index.fract() == 0.0 {
                            value = shared.get(index as usize).cloned().unwrap_or_default();
                        }
                    }
                    (Some("inlineStr"), _) => value = texts(inner),
                    (Some("b"), _) => value = if v.as_deref() == Some("1") { "TRUE" } else { "FALSE" }.to_string(),
                    (_, None) => {
                        // A formula that was never calculated (the file was written by a tool, not saved by
                        // Excel): show the formula.
                        if let Some(f) = re!(r"<f(?:\s[^>]*)?>([^<]*)</f>").captures(inner).map(|c| c[1].to_string()).filter(|f| !f.is_empty()) {
                            value = format!("={}", decode_xml(&f));
                        }
                    }
                    (kind, Some(v)) => {
                        value = decode_xml(v);
                        let style = number(&attr_of(tag, "s").unwrap_or_else(|| "-1".to_string()));
                        let dated = style >= 0.0 && style.fract() == 0.0 && dates.contains(&(style as usize));
                        if kind.is_none() && dated && re!(r"^[0-9]+(\.[0-9]+)?$").is_match(&value) {
                            value = excel_date(number(&value))?;
                        }
                    }
                }
                while cells.len() + 1 < col {
                    cells.push(String::new());
                }
                let value = re!(r"[\t\r\n]+").replace_all(&value, " ").into_owned();
                match cells.get_mut(col - 1) {
                    Some(cell) => *cell = value,
                    None => cells.push(value),
                }
            }
            let row_number = re!("\\sr=\"([0-9]+)\"").captures(&row[0]).map(|c| c[1].to_string()).unwrap_or_else(|| row_count.to_string());
            lines.push(format!("{row_number}\t{}", cells.join("\t").trim_end_matches(is_js_space)));
        }
        let note = if row_count > lines.len() { format!("\n[{} more row(s) not shown]", row_count - lines.len()) } else { String::new() };
        sheets.push(SheetText { name, rows: row_count, text: lines.join("\n") + &note });
    }
    Ok(sheets)
}

/* ---------- PowerPoint ---------- */

fn drawing_paragraphs(xml: &str) -> Vec<String> {
    let mut out = Vec::new();
    for p in re!(r"(?s)<a:p>(.*?)</a:p>").captures_iter(xml) {
        let mut text = String::new();
        for m in re!(r"<a:t>([^<]*)</a:t>|<a:br(?:\s[^>]*)?/>").captures_iter(&p[1]) {
            match m.get(1) {
                Some(inner) => text.push_str(&decode_xml(inner.as_str())),
                None => text.push('\n'),
            }
        }
        if !js_trim(&text).is_empty() {
            out.push(js_trim(&text).to_string());
        }
    }
    out
}

/// The notes page repeats the slide number in a field placeholder; the shape that holds it is dropped. Upstream's
/// `/<p:sp>(?:(?!<\/p:sp>)[\s\S])*?<p:ph\s[^>]*type="sldNum"[\s\S]*?<\/p:sp>/g`, by hand.
fn without_slide_number(xml: &str) -> String {
    let (open, close) = ("<p:sp>", "</p:sp>");
    let mut out = String::new();
    let mut at = 0;
    while let Some(start) = xml[at..].find(open).map(|i| at + i) {
        let Some(end) = xml[start..].find(close).map(|i| start + i) else { break };
        match re!("<p:ph\\s[^>]*type=\"sldNum\"").find(&xml[start + open.len()..end]) {
            Some(_) => {
                out.push_str(&xml[at..start]);
                at = end + close.len();
            }
            None => {
                out.push_str(&xml[at..start + open.len()]);
                at = start + open.len();
            }
        }
    }
    out.push_str(&xml[at..]);
    out
}

pub struct SlideText {
    pub index: usize,
    pub text: String,
    pub notes: String,
}

pub fn read_pptx(zip: &ZipArchive) -> Result<Vec<SlideText>, String> {
    let rels = relationships(zip, "ppt/presentation.xml")?;
    let mut slides: Vec<SlideText> = Vec::new();
    let presentation = zip.text("ppt/presentation.xml")?;
    let list = re!(r"(?s)<p:sldIdLst>(.*?)</p:sldIdLst>").captures(&presentation).map(|c| c[1].to_string()).unwrap_or_default();
    for m in re!(r"<p:sldId\s[^>]*>").find_iter(&list) {
        let Some(target) = target_of(&rels, attr_of(m.as_str(), "r:id")).filter(|t| zip.has(t)) else { continue };
        let slide_rels = relationships(zip, target)?;
        let notes_part = slide_rels.iter().find(|r| r.kind.ends_with("/notesSlide")).map(|r| r.target.as_str()).filter(|t| !t.is_empty());
        let mut notes = String::new();
        if let Some(part) = notes_part.filter(|part| zip.has(part)) {
            notes = drawing_paragraphs(&without_slide_number(&zip.text(part)?)).join("\n");
        }
        slides.push(SlideText { index: slides.len() + 1, text: drawing_paragraphs(&zip.text(target)?).join("\n"), notes });
    }
    Ok(slides)
}

/* ---------- one entry point ---------- */

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OfficeKind {
    Docx,
    Xlsx,
    Pptx,
}

/// The kind of an Office file by its extension (with its dot, in lower case).
pub fn office_kind(extension: &str) -> Result<OfficeKind, String> {
    match extension {
        ".docx" | ".dotx" => Ok(OfficeKind::Docx),
        ".xlsx" | ".xlsm" => Ok(OfficeKind::Xlsx),
        ".pptx" | ".potx" => Ok(OfficeKind::Pptx),
        other => Err(format!("unsupported Office file type \"{other}\": .docx, .xlsx and .pptx are supported (the old binary .doc/.xls/.ppt formats are not)")),
    }
}

/// The text of an Office file, given its bytes and its extension.
pub fn read_office(bytes: Vec<u8>, extension: &str, max_rows_per_sheet: usize) -> Result<String, String> {
    let kind = office_kind(extension)?;
    let zip = ZipArchive::new(bytes)?;
    Ok(match kind {
        OfficeKind::Docx => read_docx(&zip)?,
        OfficeKind::Xlsx => read_xlsx(&zip, max_rows_per_sheet)?
            .iter()
            .map(|s| format!("## Sheet \"{}\" ({} row(s); first column is the row number, cells are tab-separated)\n{}", s.name, s.rows, s.text))
            .collect::<Vec<_>>()
            .join("\n\n"),
        OfficeKind::Pptx => read_pptx(&zip)?
            .iter()
            .map(|s| {
                let notes = if s.notes.is_empty() { String::new() } else { format!("\n\nNotes:\n{}", s.notes) };
                format!("## Slide {}\n{}{notes}", s.index, if s.text.is_empty() { "(no text)" } else { &s.text })
            })
            .collect::<Vec<_>>()
            .join("\n\n"),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn entities_and_dates() {
        assert_eq!(decode_xml("a &lt;b&gt; &amp;amp; &#945;&#x3b2; &quot;q&quot; &apos;"), "a <b> &amp; αβ \"q\" '");
        assert_eq!(excel_date(46000.0).unwrap(), "2025-12-09");
        assert_eq!(excel_date(46000.5).unwrap(), "2025-12-09 12:00:00");
        assert_eq!(excel_date(1.0).unwrap(), "1899-12-31");
        assert_eq!(excel_date(25569.0).unwrap(), "1970-01-01");
    }

    #[test]
    fn the_shape_with_the_slide_number_is_dropped() {
        let xml = "<a><p:sp><x/><a:p><a:t>keep</a:t></a:p></p:sp><p:sp><p:ph idx=\"1\" type=\"sldNum\"/><a:p><a:t>7</a:t></a:p></p:sp><p:sp>last</p:sp></a>";
        assert_eq!(without_slide_number(xml), "<a><p:sp><x/><a:p><a:t>keep</a:t></a:p></p:sp><p:sp>last</p:sp></a>");
    }

    #[test]
    fn columns_and_paths() {
        assert_eq!((column_number("A1"), column_number("Z9"), column_number("AB12"), column_number("")), (1, 26, 28, 1));
        assert_eq!(normalize("ppt/slides/../notesSlides/n1.xml"), "ppt/notesSlides/n1.xml");
        assert_eq!(normalize("./_rels/.rels"), "_rels/.rels");
        assert_eq!((dirname("xl/workbook.xml"), dirname("a.xml"), basename("xl/workbook.xml")), ("xl", ".", "workbook.xml"));
    }
}
