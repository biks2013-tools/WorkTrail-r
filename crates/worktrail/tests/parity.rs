//! Side by side with upstream: the same commands are given to Worktree's command and to `worktrail`, each on a
//! folder of its own, and what they print, their exit codes and the files they leave are compared
//! (docs/design/project-design.md, section 11).
//!
//! Needs Node and upstream built. Run it with `test_scripts/parity.sh`, which names upstream's program in
//! `WORKTRAIL_UPSTREAM_CLI`; without that the test is not run (`#[ignore]`).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;

enum Step {
    /// A command; `{root}` and `{out}` are replaced by the program's own folders.
    Run(&'static [&'static str]),
    /// The same, with text on standard input.
    RunWith(&'static [&'static str], &'static str),
    Mkdir(&'static str),
    Write(&'static str, &'static str),
    Rename(&'static str, &'static str),
    /// A file of the same bytes in both.
    Bytes(&'static str, fn() -> Vec<u8>),
    /// The time of a file, in seconds since 1970, in both.
    Touch(&'static str, u64),
    /// The time zone both programs run in from here on.
    Zone(&'static str),
    /// A command whose answers are not compared (they hold what may differ, as the size of a ZIP file); both
    /// must succeed.
    Quiet(&'static [&'static str]),
    /// Each program gets, at the second path, the file the other one has at the first.
    Cross(&'static str, &'static str),
    /// A command compared with its times as they are (they must come from the files, not from the clock).
    Exact(&'static [&'static str]),
    /// The time of a file must be this, in both.
    Mtime(&'static str, u64),
    /// A command run without the setting that names the mail command.
    NoMail(&'static [&'static str]),
    /// A command run without the setting that names LibreOffice.
    NoSoffice(&'static [&'static str]),
    /// A command whose answer holds sizes of files the two programs pack differently (a Word, Excel or
    /// PowerPoint file is a ZIP): compared but for the sizes.
    Loose(&'static [&'static str]),
    /// The same, with text on standard input.
    LooseWith(&'static [&'static str], &'static str),
    /// A Word, Excel or PowerPoint file both made: the same parts in the same order, each the same (but for the
    /// moment it was made and the name of the program; a PNG by its pixels).
    Office(&'static str),
    /// A file both made: the same bytes.
    SameBytes(&'static str),
    /// A command that writes a page and names it (`file` of its answer): the answers are compared, and the two
    /// pages, which must be the same to the letter but for the programs' folders, names, times and ids.
    Page(&'static [&'static str]),
    /// From here on both programs are given a meetings folder (`{out}/meetings`).
    Meetings,
}

/// Office files small enough to read here, and long enough that their parts are deflated.
mod fixtures {
    use worktrail_office::zip::{ZipFile, write_zip};

    fn zip(parts: &[(&str, String)]) -> Vec<u8> {
        write_zip(&parts.iter().map(|(name, data)| ZipFile { name, data: data.as_bytes(), modified: None }).collect::<Vec<_>>())
    }

    pub fn docx() -> Vec<u8> {
        let mut body = String::from(concat!(
            "<w:p><w:pPr><w:pStyle w:val=\"Titre1\"/></w:pPr><w:r><w:t>Offer &amp; terms</w:t></w:r></w:p>\n",
            "<w:p><w:pPr><w:pStyle w:val=\"T\"/></w:pPr><w:r><w:t>The title</w:t></w:r></w:p>",
            "<w:p><w:pPr><w:pStyle w:val=\"Sub\"/></w:pPr><w:r><w:t>Third level</w:t></w:r></w:p>",
            "<w:p><w:r><w:t xml:space=\"preserve\">First </w:t></w:r><w:r><w:tab/><w:t>then &#945;&#x3b2; &lt;tag&gt; &#128512;</w:t><w:br/><w:t>next line</w:t><w:cr/><w:t>and one more</w:t></w:r></w:p>",
            "<w:p w:rsidR=\"00AA\"><w:pPr><w:numPr><w:ilvl w:val=\"0\"/></w:numPr></w:pPr><w:r><w:t>a point</w:t></w:r></w:p>",
            "<w:p></w:p><w:p><w:r><w:t>   </w:t></w:r></w:p>",
            "<w:tbl><w:tr><w:tc><w:p><w:r><w:t>A</w:t></w:r></w:p><w:p><w:r><w:t>B</w:t></w:r></w:p></w:tc><w:tc><w:p><w:r><w:t>C</w:t></w:r></w:p></w:tc></w:tr>",
            "<w:tr w:rsidR=\"1\"><w:tc><w:p></w:p></w:tc><w:tc><w:p><w:r><w:t>D\nE</w:t></w:r></w:p></w:tc></w:tr></w:tbl>",
        ));
        for n in 1..=40 {
            body.push_str(&format!("<w:p w:rsidR=\"00B{n}\"><w:r><w:t>Paragraph number {n} of the body.</w:t></w:r></w:p>\n"));
        }
        let document = format!("<?xml version=\"1.0\"?><w:document xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\"><w:body>{body}<w:sectPr/></w:body></w:document>");
        let styles = concat!(
            "<w:styles><w:style w:type=\"paragraph\" w:styleId=\"Titre1\"><w:name w:val=\"heading 1\"/></w:style>",
            "<w:style w:type=\"paragraph\" w:styleId=\"T\">\n<w:name w:val=\"Title\"/></w:style>",
            "<w:style w:type=\"paragraph\" w:styleId=\"Sub\"><w:name w:val=\"Heading 3\"/></w:style>",
            "<w:style w:type=\"paragraph\" w:styleId=\"Body\"><w:name w:val=\"heading 7\"/></w:style></w:styles>"
        );
        zip(&[("word/document.xml", document), ("word/styles.xml", styles.to_string())])
    }

    pub fn xlsx() -> Vec<u8> {
        let workbook = concat!(
            "<workbook xmlns:r=\"r\"><sheets><sheet name=\"Costs &amp; dates\" sheetId=\"1\" r:id=\"rId1\"/>",
            "<sheet name=\"Prefixed\" sheetId=\"2\" r:id=\"rId2\"/><sheet name=\"Gone\" sheetId=\"3\" r:id=\"rId9\"/>",
            "<sheet name=\"Outside\" sheetId=\"4\" r:id=\"rId4\"/></sheets></workbook>"
        );
        let rels = concat!(
            "<Relationships><Relationship Id=\"rId1\" Type=\"t/worksheet\" Target=\"worksheets/sheet1.xml\"/>",
            "<Relationship Id=\"rId2\" Type=\"t/worksheet\" Target=\"/xl/worksheets/../worksheets/sheet2.xml\"/>",
            "<Relationship Id=\"rId3\" Type=\"t/styles\" Target=\"styles.xml\"/>",
            "<Relationship Id=\"rId4\" Type=\"t/worksheet\" Target=\"http://example.invalid/x.xml\" TargetMode=\"External\"/></Relationships>"
        );
        let shared = "<sst><si><t>Item</t></si><si><r><t>Rich </t></r><r><t>text</t></r><rPh sb=\"0\"><t>ph</t></rPh></si><si/><si><t xml:space=\"preserve\">Line\none\ttab </t></si></sst>";
        let styles = concat!(
            "<styleSheet><numFmts count=\"2\"><numFmt numFmtId=\"164\" formatCode=\"dd/mm/yyyy\"/><numFmt numFmtId=\"165\" formatCode=\"0.00 &quot;days&quot;\"/>",
            "<numFmt numFmtId=\"166\" formatCode=\"[Red]0.0\"/></numFmts>",
            "<cellStyleXfs><xf numFmtId=\"14\"/></cellStyleXfs>",
            "<cellXfs count=\"5\"><xf numFmtId=\"0\"/><xf numFmtId=\"14\"/><xf numFmtId=\"164\"/><xf numFmtId=\"165\"/><xf numFmtId=\"166\"/></cellXfs></styleSheet>"
        );
        let mut rows = String::from(concat!(
            "<row r=\"1\"><c r=\"A1\" t=\"s\"><v>0</v></c><c r=\"B1\" t=\"s\"><v>1</v></c><c r=\"D1\" t=\"inlineStr\"><is><t>inline</t></is></c></row>",
            "<row r=\"2\" spans=\"1:6\"><c r=\"A2\"><v>12.5</v></c><c r=\"B2\" s=\"1\"><v>46000</v></c><c r=\"C2\" s=\"2\"><v>46000.75</v></c><c r=\"D2\" s=\"3\"><v>3</v></c>",
            "<c r=\"E2\" t=\"b\"><v>1</v></c><c r=\"F2\" t=\"b\"><v>0</v></c><c r=\"G2\" s=\"4\"><v>2.5</v></c><c r=\"H2\" s=\"1\"><v>0.5</v></c><c r=\"I2\" s=\"1\"><v>-3</v></c></row>",
            "<row r=\"4\"><c r=\"A4\"><f>SUM(A1:A2)&amp;\"x\"</f></c><c r=\"B4\" t=\"str\"><f>A1</f><v>a &amp; b</v></c><c r=\"C4\" t=\"s\"><v>3</v></c><c r=\"E4\"/><c r=\"G4\" t=\"s\"><v>99</v></c><c r=\"AB4\"><v>1e3</v></c></row>",
            "<row><c><v>no numbers</v></c><c r=\"A5\"><v>again</v></c></row>",
        ));
        for n in 6..=520 {
            rows.push_str(&format!("<row r=\"{n}\"><c r=\"A{n}\"><v>{n}</v></c><c r=\"B{n}\" t=\"s\"><v>0</v></c></row>"));
        }
        let sheet1 = format!("<worksheet><sheetData>{rows}</sheetData></worksheet>");
        let mut prefixed = String::new();
        for n in 1..=30 {
            prefixed.push_str(&format!("<x:row r=\"{n}\"><x:c r=\"A{n}\" t=\"inlineStr\"><x:is><x:t>prefixed {n}</x:t></x:is></x:c><x:c r=\"C{n}\"><x:v>{n}</x:v></x:c></x:row>"));
        }
        let sheet2 = format!("<x:worksheet xmlns:x=\"m\"><x:sheetData>{prefixed}</x:sheetData></x:worksheet>");
        zip(&[
            ("xl/workbook.xml", workbook.to_string()),
            ("xl/_rels/workbook.xml.rels", rels.to_string()),
            ("xl/sharedStrings.xml", shared.to_string()),
            ("xl/styles.xml", styles.to_string()),
            ("xl/worksheets/sheet1.xml", sheet1),
            ("xl/worksheets/sheet2.xml", sheet2),
        ])
    }

    pub fn pptx() -> Vec<u8> {
        let presentation = "<p:presentation><p:sldMasterIdLst><p:sldMasterId id=\"1\" r:id=\"rId1\"/></p:sldMasterIdLst><p:sldIdLst><p:sldId id=\"256\" r:id=\"rId2\"/><p:sldId id=\"257\" r:id=\"rId3\"/><p:sldId id=\"258\" r:id=\"rId7\"/></p:sldIdLst></p:presentation>";
        let rels = "<Relationships><Relationship Id=\"rId2\" Type=\"t/slide\" Target=\"slides/slide1.xml\"/><Relationship Id=\"rId3\" Type=\"t/slide\" Target=\"slides/slide2.xml\"/></Relationships>";
        let mut text = String::from("<a:p><a:r><a:t>Title &amp; more</a:t></a:r></a:p><a:p><a:r><a:t>line one</a:t></a:r><a:br/><a:r><a:t>line two</a:t></a:r></a:p><a:p><a:endParaRPr/></a:p><a:p><a:pPr lvl=\"1\"/><a:r><a:rPr lang=\"el\"/><a:t>Ελληνικά</a:t></a:r></a:p>");
        for n in 1..=30 {
            text.push_str(&format!("<a:p><a:r><a:t>Point {n} of the slide</a:t></a:r></a:p>"));
        }
        let slide1 = format!("<p:sld><p:cSld><p:spTree><p:sp><p:txBody>{text}</p:txBody></p:sp></p:spTree></p:cSld></p:sld>");
        let slide1_rels = "<Relationships><Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/slideLayout\" Target=\"../slideLayouts/slideLayout1.xml\"/><Relationship Id=\"rId2\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/notesSlide\" Target=\"../notesSlides/notesSlide1.xml\"/></Relationships>";
        let mut notes = String::from("<p:notes><p:cSld><p:spTree><p:sp><p:nvSpPr><p:nvPr><p:ph type=\"sldImg\"/></p:nvPr></p:nvSpPr></p:sp><p:sp><p:nvSpPr><p:nvPr><p:ph type=\"body\" idx=\"1\"/></p:nvPr></p:nvSpPr><p:txBody><a:p><a:r><a:t>Speaker notes here</a:t></a:r></a:p>");
        for n in 1..=20 {
            notes.push_str(&format!("<a:p><a:r><a:t>Note {n}</a:t></a:r></a:p>"));
        }
        notes.push_str("</p:txBody></p:sp><p:sp><p:nvSpPr><p:nvPr><p:ph type=\"sldNum\" sz=\"quarter\" idx=\"5\"/></p:nvPr></p:nvSpPr><p:txBody><a:p><a:fld><a:t>1</a:t></a:fld></a:p></p:txBody></p:sp><p:sp><p:txBody><a:p><a:r><a:t>After the number</a:t></a:r></a:p></p:txBody></p:sp></p:spTree></p:cSld></p:notes>");
        let slide2 = "<p:sld><p:cSld><p:spTree><p:pic/></p:spTree></p:cSld></p:sld>";
        zip(&[
            ("ppt/presentation.xml", presentation.to_string()),
            ("ppt/_rels/presentation.xml.rels", rels.to_string()),
            ("ppt/slides/slide1.xml", slide1),
            ("ppt/slides/_rels/slide1.xml.rels", slide1_rels.to_string()),
            ("ppt/notesSlides/notesSlide1.xml", notes),
            ("ppt/slides/slide2.xml", slide2.to_string()),
        ])
    }

    /// A Word file whose main part is missing, and one that is not an archive at all.
    pub fn broken_docx() -> Vec<u8> {
        zip(&[("word/other.xml", "<x/>".to_string())])
    }

    pub fn not_a_zip() -> Vec<u8> {
        b"this is not an archive".to_vec()
    }

    /// A PDF with these pages, each a list of lines (Helvetica, plain letters), on pages of the size given.
    fn pdf(size: (u32, u32), pages: &[Vec<String>]) -> Vec<u8> {
        let mut objects: Vec<String> = vec![
            "<< /Type /Catalog /Pages 2 0 R >>".to_string(),
            format!("<< /Type /Pages /Kids [{}] /Count {} /MediaBox [0 0 {} {}] >>", (0..pages.len()).map(|i| format!("{} 0 R", 4 + 2 * i)).collect::<Vec<_>>().join(" "), pages.len(), size.0, size.1),
            "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>".to_string(),
        ];
        for (i, lines) in pages.iter().enumerate() {
            let mut content = format!("BT /F1 16 Tf 60 {} Td", size.1 - 80);
            for line in lines {
                content.push_str(&format!(" ({line}) Tj 0 -26 Td"));
            }
            content.push_str(" ET");
            objects.push(format!("<< /Type /Page /Parent 2 0 R /Resources << /Font << /F1 3 0 R >> >> /Contents {} 0 R >>", 5 + 2 * i));
            objects.push(format!("<< /Length {} >>\nstream\n{content}\nendstream", content.len()));
        }
        let mut out = String::from("%PDF-1.4\n");
        let mut offsets = Vec::new();
        for (i, object) in objects.iter().enumerate() {
            offsets.push(out.len());
            out.push_str(&format!("{} 0 obj\n{object}\nendobj\n", i + 1));
        }
        let xref = out.len();
        out.push_str(&format!("xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1));
        for offset in offsets {
            out.push_str(&format!("{offset:010} 00000 n \n"));
        }
        out.push_str(&format!("trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n", objects.len() + 1));
        out.into_bytes()
    }

    fn page(title: &str, lines: usize, about: &str) -> Vec<String> {
        std::iter::once(title.to_string()).chain((1..=lines).map(|n| format!("Line {n} about {about}: the quick brown fox jumps over the lazy dog."))).collect()
    }

    /// A report of four pages, and a later version of it: page 2 changed, a page put in, the last page gone.
    pub fn pdf_v1() -> Vec<u8> {
        pdf((612, 792), &[page("Quarterly report", 6, "revenue"), page("Costs by unit", 8, "costs"), page("Risks and open points", 5, "risks"), page("Appendix of tables", 7, "tables")])
    }

    pub fn pdf_v2() -> Vec<u8> {
        let mut costs = page("Costs by unit", 8, "costs");
        costs[3] = "Line 3 about costs: the slow red fox walks under the eager cat.".to_string();
        costs.push("A closing line that was not there before, with new words in it.".to_string());
        pdf((612, 792), &[page("Quarterly report", 6, "revenue"), page("A new page on staffing", 6, "people"), costs, page("Risks and open points", 5, "risks")])
    }

    /// Pages that say nothing.
    pub fn pdf_blank() -> Vec<u8> {
        pdf((612, 792), &[vec![], vec![], vec![]])
    }

    /// What the stand-in for LibreOffice gives as the PDF of any file: three slides, 16 by 9.
    pub fn pdf_slides() -> Vec<u8> {
        pdf((960, 540), &[page("First slide", 3, "the plan"), page("Second slide", 4, "the numbers"), page("Third slide", 2, "the end")])
    }

    /// PDFs made by macOS itself (its print filter, `cupsfilter`, from tests/samples/greek.txt and greek2.txt):
    /// Greek and English text in embedded fonts, packed streams, lines the filter wrapped. The second is a later
    /// version of the first: two words changed on its first page and a page put in.
    pub fn pdf_greek() -> Vec<u8> {
        include_bytes!("samples/greek.pdf").to_vec()
    }

    pub fn pdf_greek2() -> Vec<u8> {
        include_bytes!("samples/greek2.pdf").to_vec()
    }

    pub fn not_a_pdf() -> Vec<u8> {
        b"%PDF-1.4 and nothing more".to_vec()
    }

    /// A PNG of 64 by 40 pixels, with its size in the file.
    pub fn png() -> Vec<u8> {
        let (w, h) = (64u32, 40u32);
        let mut raw = Vec::new();
        for y in 0..h {
            raw.push(0);
            for x in 0..w {
                raw.extend([(x * 4) as u8, (y * 6) as u8, ((x + y) * 2) as u8]);
            }
        }
        let chunk = |kind: &[u8; 4], body: &[u8]| {
            let mut out = (body.len() as u32).to_be_bytes().to_vec();
            out.extend(kind);
            out.extend(body);
            let mut sum = kind.to_vec();
            sum.extend(body);
            out.extend(worktrail_office::zip::crc32(&sum).to_be_bytes());
            out
        };
        let mut head = w.to_be_bytes().to_vec();
        head.extend(h.to_be_bytes());
        head.extend([8, 2, 0, 0, 0]);
        let mut out = vec![0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a];
        out.extend(chunk(b"IHDR", &head));
        out.extend(chunk(b"IDAT", &miniz_oxide::deflate::compress_to_vec_zlib(&raw, 6)));
        out.extend(chunk(b"IEND", &[]));
        out
    }

    /// Text that deflates to much less than it is.
    pub fn long_text() -> Vec<u8> {
        (1..=400).map(|n| format!("line {n} of a text that says the same thing again and again\n")).collect::<String>().into_bytes()
    }
}

use Step::*;

const STEPS: &[Step] = &[
    Run(&["tree"]),
    Run(&["init"]),
    Run(&["init"]),
    Run(&["tree"]),
    Run(&["node", "add", "/", "Τράπεζα", "--kind", "folder"]),
    Run(&["node", "add", "Τράπεζα", "AI Hub", "--kind", "project", "--status", "active", "--tag", "a", "--tag", "b", "--tag", "a"]),
    Run(&["node", "add", "Τράπεζα/AI Hub", "  Project: X/Y  ", "--kind", "topic"]),
    Run(&["node", "add", "/", "alpha", "--kind", "topic"]),
    Run(&["node", "add", "/", "Beta", "--kind", "topic"]),
    Run(&["node", "add", "/", "éclair", "--kind", "topic"]),
    Run(&["node", "add", "/", "Άλφα", "--kind", "topic"]),
    Run(&["node", "add", "/", "άλλο", "--kind", "topic"]),
    Run(&["node", "add", "/", "10 things", "--kind", "topic"]),
    Run(&["node", "add", "/", "2 things", "--kind", "topic"]),
    Run(&["node", "add", "/", "Zeta", "--kind", "folder"]),
    Run(&["node", "add", "/", "beta", "--kind", "topic"]),
    Run(&["node", "add", "/", "__", "--kind", "topic"]),
    Run(&["node", "add", "/", "x"]),
    Run(&["node", "add", "/", "x", "--kind", "thing"]),
    Run(&["node", "add", "nowhere", "x", "--kind", "topic"]),
    Run(&["tree"]),
    Run(&["tree", "--json"]),
    Run(&["tree", "--depth", "1"]),
    Run(&["tree", "Τράπεζα", "--depth", "1", "--json"]),
    Run(&["tree", "--depth", "0"]),
    Run(&["tree", "--depth", "x"]),
    Run(&["node", "show", "AI Hub"]),
    Run(&["node", "show", "ai hub"]),
    Run(&["node", "show", "Τράπεζα/AI Hub/Project- X-Y"]),
    Run(&["node", "show", "missing"]),
    Run(&["node", "show", "/"]),
    Run(&["node", "set", "AI Hub"]),
    Run(&["node", "set", "AI Hub", "--tag", "c", "--untag", "a", "--status", "", "--kind", "topic"]),
    Run(&["node", "set", "AI Hub", "--title", "AI Centre", "--status", "quiet"]),
    Run(&["node", "rename", "alpha", "Alpha One"]),
    Run(&["node", "rename", "Alpha One", "Beta"]),
    Run(&["node", "move", "Alpha One", "Zeta"]),
    Run(&["node", "move", "Zeta", "Zeta/Alpha One"]),
    Run(&["node", "move", "Zeta/Alpha One", "/"]),
    Run(&["note", "add", "Beta", "  first note  "]),
    RunWith(&["note", "add", "Beta", "-"], "δεύτερη σημείωση\nwith two lines\n"),
    Run(&["note", "add", "Beta", "   "]),
    Run(&["note", "show", "Beta"]),
    Run(&["note", "show", "Zeta"]),
    Run(&["ref", "add", "Beta", "Zeta"]),
    Run(&["ref", "add", "Beta", "Zeta"]),
    Run(&["ref", "add", "Beta", "Zeta", "--note", "see also"]),
    Run(&["ref", "add", "Beta", "Beta"]),
    Run(&["ref", "add", "éclair", "Zeta", "--note", "n"]),
    Run(&["ref", "list", "Zeta"]),
    Run(&["ref", "list", "Beta"]),
    Run(&["ref", "remove", "Beta", "Zeta"]),
    Run(&["ref", "remove", "Beta", "Zeta"]),
    Run(&["node", "hide", "éclair"]),
    Run(&["node", "archive", "éclair"]),
    Run(&["tree"]),
    Run(&["node", "unhide", "éclair"]),
    Run(&["node", "unarchive", "éclair"]),
    Run(&["node", "order", "/", "Zeta", "2 things", "Άλφα"]),
    Run(&["tree", "--depth", "1"]),
    Run(&["node", "order", "/", "Zeta", "zeta"]),
    Run(&["node", "order", "/", "nothing"]),
    Run(&["node", "order", "/"]),
    Run(&["node", "order", "Τράπεζα", "AI Centre"]),
    // Folders made outside the tool.
    Mkdir("{root}/Zeta/plain"),
    Mkdir("{root}/Zeta/deep/inner/leaf"),
    Mkdir("{root}/Loose/Inner"),
    Mkdir("{root}/_private"),
    Write("{root}/Zeta/plain/readme.txt", "x"),
    Write("{root}/Zeta/.hidden", "x"),
    Run(&["scan"]),
    Run(&["scan", "--depth", "1"]),
    Run(&["scan", "{root}/Zeta", "--depth", "2"]),
    Run(&["scan", "{root}/none"]),
    Run(&["adopt"]),
    Run(&["adopt", "--node", "Zeta/deep/inner/leaf=topic", "--node", "Loose=project", "--node", "Zeta=folder"]),
    Run(&["adopt", "--node", "Loose/_x=topic"]),
    Run(&["adopt", "--node", "Loose/Inner"]),
    Run(&["refresh", "--dry-run"]),
    Rename("{root}/Beta", "{root}/Beta Renamed"),
    Mkdir("{root}/Beta Renamed/new folder"),
    Run(&["refresh", "--dry-run"]),
    Run(&["refresh"]),
    Run(&["refresh", "Zeta"]),
    Run(&["tree"]),
    // A project collection whose folder is outside the root.
    Mkdir("{out}/Outside/Sub"),
    Run(&["top", "add", "{out}/Outside", "--kind", "project"]),
    Run(&["top", "add", "{out}/Outside", "--kind", "project"]),
    Run(&["top", "add", "{root}/Zeta", "--kind", "project"]),
    Run(&["top", "list"]),
    Run(&["adopt", "--node", "Outside/Sub=topic"]),
    Run(&["tree", "--json"]),
    Run(&["scan", "--depth", "1"]),
    Run(&["node", "move", "Outside", "Zeta"]),
    Run(&["node", "remove", "Outside", "--confirm"]),
    Run(&["node", "release", "Outside"]),
    Run(&["node", "rename", "Outside", "Outside Two"]),
    Run(&["top", "list"]),
    Run(&["top", "remove", "Zeta"]),
    Run(&["top", "remove", "Outside Two"]),
    Run(&["top", "list"]),
    // Leaving the tree and coming back; the trash.
    Run(&["ref", "add", "éclair", "Zeta/deep/inner/leaf"]),
    Run(&["node", "release", "Zeta/deep"]),
    Run(&["tree"]),
    Run(&["adopt", "--node", "Zeta/deep/inner/leaf=project"]),
    Run(&["node", "remove", "Zeta"]),
    Run(&["node", "remove", "Zeta", "--confirm"]),
    Run(&["tree", "--json"]),
    Run(&["ref", "list", "éclair"]),
    // The user's files under a node: marks, hidden, notes, folders, moves, renames, removal.
    Run(&["node", "add", "/", "Files", "--kind", "project"]),
    Run(&["node", "add", "Files", "Child", "--kind", "topic"]),
    Mkdir("{root}/Files/Contracts/2024"),
    Mkdir("{root}/Files/Contracts/Παλιά"),
    Mkdir("{root}/Files/7"),
    Mkdir("{root}/Files/_own"),
    Write("{root}/Files/Contracts/offer.pdf", "pdf"),
    Write("{root}/Files/Contracts/2024/Notes.MD", "# n"),
    Write("{root}/Files/Contracts/Παλιά/σύμβαση.docx", "docx"),
    Write("{root}/Files/7/x.txt", "x"),
    Write("{root}/Files/read me.txt", "hello"),
    Write("{root}/Files/.dot", "x"),
    Write("{root}/Files/Child/inner.txt", "x"),
    Run(&["file", "list", "Files"]),
    Run(&["file", "list", "Files", "--recursive"]),
    Run(&["file", "list", "/"]),
    Run(&["file", "list"]),
    Run(&["file", "mark", "Files", "Contracts"]),
    Run(&["file", "mark", "Files", "Contracts", "--as", "paper"]),
    Run(&["file", "mark", "Files", "nothing", "--as", "document"]),
    Run(&["file", "mark", "Files", " Contracts / ", "read me.txt", "7", "--as", "document"]),
    Run(&["file", "mark", "Files", "Contracts/2024", "--as", "meeting"]),
    Run(&["file", "mark", "Files", "read me.txt", "--as", "none"]),
    Run(&["file", "hide", "Files", "Contracts/Παλιά", "7/x.txt", "7"]),
    Run(&["file", "unhide", "Files", "7"]),
    Run(&["file", "hide", "Files", "gone"]),
    Run(&["annotate", "Files", "Contracts/offer.pdf", "  the signed one  "]),
    Run(&["annotate", "Files", "{root}/Files/7", "a folder"]),
    Run(&["annotate", "Files", "read me.txt", "to go"]),
    Run(&["annotate", "Files", "read me.txt", " "]),
    Run(&["annotate", "Files", "node.json", "x"]),
    Run(&["annotate", "Files", "../Beta", "x"]),
    Run(&["annotate", "Files", "nothing.txt", "x"]),
    Run(&["annotate", "Files", "_own", "the tree's folder"]),
    Run(&["file", "list", "Files"]),
    Run(&["node", "show", "Files"]),
    Run(&["tree", "Files"]),
    Run(&["file", "mkdir", "Files", "New/Deeper"]),
    Run(&["file", "mkdir", "Files", "New/Deeper"]),
    Run(&["file", "mkdir", "Files", "read me.txt/x"]),
    Run(&["file", "mkdir", "Files", "Child/x"]),
    Run(&["file", "mkdir", "Files", "_x"]),
    Run(&["file", "mkdir", "Files", "a:b"]),
    Run(&["file", "mkdir", "Files", " / "]),
    Run(&["file", "move", "Files", "read me.txt"]),
    Run(&["file", "move", "Files", "read me.txt", "--to", "Nowhere"]),
    Run(&["file", "move", "Files", "read me.txt", "--to", "/"]),
    Run(&["file", "move", "Files", "Contracts", "--to", "Contracts/2024"]),
    Run(&["file", "move", "Files", "Contracts/offer.pdf", "Contracts/2024", "Contracts/2024/Notes.MD", "7", "--to", "New/Deeper"]),
    Run(&["file", "move", "Files", "New/Deeper/offer.pdf", "--to", ""]),
    Write("{root}/Files/New/offer.pdf", "other"),
    Run(&["file", "move", "Files", "New/offer.pdf", "--to", "/"]),
    Run(&["file", "rename", "Files", "New/Deeper/7", "Seven"]),
    Run(&["file", "rename", "Files", "New/Deeper/Seven", "Seven"]),
    Run(&["file", "rename", "Files", "New/Deeper/Seven", "2024"]),
    Run(&["file", "rename", "Files", "New/Deeper/Seven", "node.json"]),
    Run(&["file", "rename", "Files", "New/Deeper/Seven", "a/b"]),
    Run(&["file", "rename", "Files", "nothing", "x"]),
    Run(&["file", "rename", "Files", "offer.pdf", "Offer.PDF"]),
    Run(&["file", "list", "Files"]),
    // Files from outside, and attachments of saved emails copied into a folder.
    Mkdir("{out}/Bring/Sub/Deeper"),
    Write("{out}/Bring/a.txt", "a"),
    Write("{out}/Bring/Sub/b.txt", "bb"),
    Write("{out}/Bring/Sub/Deeper/c.txt", "ccc"),
    Write("{out}/Bring/.hidden", "x"),
    Write("{out}/single.txt", "one"),
    Mkdir("{out}/ANode"),
    Write("{out}/ANode/node.json", "{}"),
    Run(&["file", "add", "Files", "{out}/single.txt", "{out}/Bring"]),
    Run(&["file", "add", "Files", "{out}/single.txt"]),
    Run(&["file", "add", "Files", "{out}/single.txt", "{out}/single.txt", "--keep-both"]),
    Run(&["file", "add", "Files", "{out}/Bring", "--to", "New", "--keep-both"]),
    Run(&["file", "add", "Files", "{out}/none.txt"]),
    Run(&["file", "add", "Files", "{out}/ANode"]),
    Run(&["file", "add", "Files", "{root}/Files/New", "--to", "New/Deeper"]),
    Run(&["file", "add", "Files", "{out}/single.txt", "--to", "Missing"]),
    Mkdir("{root}/Files/_emails/m1/attachments"),
    Write(
        "{root}/Files/_emails/m1/email.json",
        "{\"key\": \"k9\", \"subject\": \"s\", \"attachments\": [{\"name\": \"plan.xlsx\", \"file\": \"attachments/plan.xlsx\"}, {\"name\": \"lost.pdf\", \"file\": \"attachments/lost.pdf\"}]}",
    ),
    Write("{root}/Files/_emails/m1/attachments/plan.xlsx", "xlsx"),
    Run(&["attachment", "copy", "Files", "_emails/m1/attachments/plan.xlsx"]),
    Run(&["attachment", "copy", "Files", "_emails/m1/attachments/plan.xlsx", "{root}/Files/_emails/m1/attachments/plan.xlsx", "--to", "New"]),
    Run(&["attachment", "copy", "Files", "_emails/m1/attachments/plan.xlsx", "--to", "New"]),
    Run(&["attachment", "copy", "Files", "_emails/m1/attachments/lost.pdf", "--to", "/"]),
    Run(&["attachment", "copy", "Files", "_emails/m1/attachments/other.pdf", "--to", "/"]),
    Run(&["annotate", "Files", "_emails/m1", "about the email"]),
    Run(&["annotate", "Files", "_emails/m1/attachments/plan.xlsx", "about the attachment"]),
    Run(&["annotate", "Files", "_emails/m1", ""]),
    Run(&["file", "remove", "Files", "New/Deeper/2024", "single.txt"]),
    Run(&["file", "remove", "Files", "New/Deeper", "New/Deeper/2024", "single.txt", "nothing", "--confirm"]),
    Run(&["file", "remove", "Files", "New/Deeper", "New/Deeper/2024", "single.txt", "--confirm"]),
    Run(&["file", "list", "Files", "--recursive"]),
    // ZIP files of a node, and a file's text in parts. (Short files: they are stored, not deflated, so the
    // size of the archive is the same in both programs.)
    Mkdir("{root}/Files/Pack/Inner"),
    Write("{root}/Files/Pack/a.txt", "abc"),
    Write("{root}/Files/Pack/Inner/β.txt", "de"),
    Write("{root}/Files/long.md", "0123456789 αβγδ 😀 end"),
    Write("{root}/Files/data.bin", "x"),
    Mkdir("{root}/Files/Empty"),
    Run(&["file", "zip", "Files", "Pack"]),
    Run(&["file", "zip", "Files", "Pack", "--to", " "]),
    Run(&["file", "zip", "Files", "Pack", "--to", "Missing/x.zip"]),
    Run(&["file", "zip", "Files", "Empty", "--to", "e"]),
    Run(&["file", "zip", "Files", "nothing", "--to", "e"]),
    Run(&["file", "zip", "Files", "Pack", "long.md", "Pack", "_emails/m1/attachments/plan.xlsx", "--to", "New/packed"]),
    Run(&["file", "zip", "Files", "Pack", "--to", "New/packed.ZIP"]),
    Run(&["file", "zip", "Files", "Pack", "--to", "New/packed.zip"]),
    Run(&["file", "zip", "Files", "long.md", "Pack/a.txt", "--to", "_x.zip"]),
    Run(&["file", "unzip", "Files", "New/packed.zip", "--list"]),
    Run(&["file", "unzip", "Files", "New/packed.zip", "--list", "--to", "x"]),
    Run(&["file", "unzip", "nowhere", "New/packed.zip", "--list", "--to", "x"]),
    Run(&["file", "unzip", "Files", "long.md", "--list"]),
    Run(&["file", "unzip", "Files", "nothing.zip"]),
    Run(&["file", "unzip", "Files", "New/packed.zip"]),
    Run(&["file", "unzip", "Files", "New/packed.zip"]),
    Run(&["file", "unzip", "Files", "New/packed.zip", "--to", "Out/Deeper"]),
    Run(&["file", "unzip", "Files", "New/packed.zip", "--to", "Out/Deeper"]),
    Run(&["file", "unzip", "Files", "New/packed.zip", "--to", "Child"]),
    Run(&["file", "unzip", "Files", "{root}/Files/New/packed.zip", "--to", "long.md"]),
    Run(&["file", "list", "Files"]),
    Run(&["file", "show", "Files", "long.md"]),
    Run(&["file", "show", "Files", "long.md", "--offset", "3", "--limit", "9"]),
    Run(&["file", "show", "Files", "long.md", "--offset", "16", "--limit", "3"]),
    Run(&["file", "show", "Files", "long.md", "--offset", "500"]),
    Run(&["file", "show", "Files", "long.md", "--limit", "0"]),
    Run(&["file", "show", "nowhere", "long.md", "--limit", "0"]),
    Run(&["file", "show", "Files", "Pack"]),
    Run(&["file", "show", "Files", "data.bin"]),
    Run(&["file", "show", "Files", "none.md"]),
    Run(&["file", "show", "Files", "node.json"]),
    Run(&["file", "show", "Files", "{root}/Files/Pack/a.txt"]),
    // Word, Excel and PowerPoint files read as text. Their parts are deflated by this project's code, so
    // upstream also shows that it unpacks what `worktrail` packs.
    Bytes("{root}/Files/report.docx", fixtures::docx),
    Bytes("{root}/Files/book.xlsx", fixtures::xlsx),
    Bytes("{root}/Files/deck.pptx", fixtures::pptx),
    Bytes("{root}/Files/broken.docx", fixtures::broken_docx),
    Bytes("{root}/Files/fake.xlsx", fixtures::not_a_zip),
    Run(&["file", "show", "Files", "report.docx"]),
    Run(&["file", "show", "Files", "report.docx", "--offset", "20", "--limit", "60"]),
    Run(&["file", "show", "Files", "book.xlsx"]),
    Run(&["file", "show", "Files", "deck.pptx"]),
    Run(&["file", "show", "Files", "fake.xlsx"]),
    Run(&["file", "unzip", "Files", "report.docx", "--list"]),
    // An archive each program made with its own deflate, read by the other one, away from UTC: the times in
    // it are on the wall clock and must come back as the same moments.
    Bytes("{root}/Files/big.txt", fixtures::long_text),
    Touch("{root}/Files/big.txt", 1_750_000_001),
    Touch("{root}/Files/Pack/a.txt", 1_767_229_199),
    Zone("Europe/Athens"),
    Quiet(&["file", "zip", "Files", "big.txt", "Pack/a.txt", "--to", "deflated"]),
    Cross("{root}/Files/deflated.zip", "{root}/Files/theirs.zip"),
    Exact(&["file", "unzip", "Files", "theirs.zip", "--list"]),
    Exact(&["file", "unzip", "Files", "deflated.zip", "--list"]),
    Run(&["file", "unzip", "Files", "theirs.zip", "--to", "FromOther"]),
    Mtime("{root}/Files/FromOther/big.txt", 1_750_000_000),
    Mtime("{root}/Files/FromOther/a.txt", 1_767_229_198),
    Run(&["file", "show", "Files", "FromOther/big.txt", "--offset", "24000"]),
    Zone("UTC"),
    Exact(&["file", "unzip", "Files", "theirs.zip", "--list"]),
    // The two archives are not the same size (each program's own deflate), so they leave the tree here.
    Rename("{root}/Files/deflated.zip", "{out}/deflated.zip"),
    Rename("{root}/Files/theirs.zip", "{out}/theirs.zip"),
    // Working folders.
    Write("{out}/draft.svg", "<svg/>"),
    Run(&["work", "list", "Files"]),
    Run(&["work", "write", "Files", "Diagram 1", "draft.svg", "{out}/draft.svg"]),
    Run(&["work", "write", "Files", "Diagram 1", "draft.svg", "{out}/draft.svg"]),
    Run(&["work", "write", "Files", "Diagram 1", "draft.svg", "{out}/draft.svg", "--overwrite"]),
    RunWith(&["work", "write", "Files", "Diagram 1", "σημείωση.txt", "-"], "από την είσοδο"),
    Run(&["work", "write", "Files", "a/b", "x.txt", "{out}/draft.svg"]),
    Run(&["work", "write", "Files", "ok", "_x.txt", "{out}/draft.svg"]),
    Run(&["work", "write", "Files", "ok", "x.txt", "{out}/missing"]),
    Run(&["work", "write", "nowhere", "ok", "x.txt", "{out}/missing"]),
    Run(&["work", "write", "Files", "another", "b.txt", "{out}/draft.svg"]),
    Run(&["work", "list", "Files"]),
    Run(&["file", "list", "Files"]),
    Run(&["work", "clear", "Files", "none"]),
    Run(&["work", "clear", "Files", "Diagram 1"]),
    Run(&["work", "clear", "Files", "another"]),
    Run(&["work", "list", "Files"]),
    // Documents: written, brought in, marked files and attachments; folders, versions, History.
    Run(&["node", "add", "/", "Docs", "--kind", "project"]),
    Write("{out}/summary.md", "# Summary\n\nκείμενο"),
    Write("{out}/empty.md", "  \n"),
    Write("{out}/report.pdf", "pdf-1"),
    Write("{out}/Report.PDF", "pdf-2"),
    Run(&["doc", "list", "Docs"]),
    Run(&["doc", "write", "Docs", "summary.md", "{out}/summary.md"]),
    Run(&["doc", "write", "Docs", "summary.md", "{out}/summary.md"]),
    Run(&["doc", "write", "Docs", "Summary.md", "{out}/summary.md", "--overwrite"]),
    RunWith(&["doc", "write", "Docs", "Σημειώσεις.txt", "-"], "γραμμή χωρίς τέλος"),
    Run(&["doc", "write", "Docs", "noext", "{out}/summary.md"]),
    Run(&["doc", "write", "Docs", "_x.md", "{out}/summary.md"]),
    Run(&["doc", "write", "Docs", "a/b.md", "{out}/summary.md"]),
    Run(&["doc", "write", "Docs", "x.docx", "{out}/summary.md"]),
    Run(&["doc", "write", "Docs", "e.md", "{out}/empty.md"]),
    Run(&["doc", "write", "Docs", "e.md", "{out}/missing.md"]),
    Run(&["doc", "write", "Docs", "in.md", "{out}/summary.md", "--folder", "Nowhere"]),
    Run(&["doc", "show", "Docs", "summ"]),
    Run(&["doc", "show", "Docs", "s"]),
    Run(&["doc", "show", "Docs", "zzz"]),
    Run(&["doc", "add", "Docs", "{out}/report.pdf", "{out}/single.txt"]),
    Run(&["doc", "add", "Docs", "{out}/Report.PDF"]),
    Run(&["doc", "add", "Docs", "{out}/Report.PDF", "--keep-both"]),
    Run(&["doc", "add", "Docs", "{out}/Bring"]),
    Run(&["doc", "add", "Docs", "{out}/none.pdf"]),
    Run(&["doc", "show", "Docs", "report.pdf"]),
    Run(&["doc", "folder", "list", "Docs"]),
    Run(&["doc", "folder", "add", "Docs", "Contracts / 2026"]),
    Run(&["doc", "folder", "add", "Docs", "contracts/2026"]),
    Run(&["doc", "folder", "add", "Docs", "Contracts/Old"]),
    Run(&["doc", "folder", "add", "Docs", "Other"]),
    Run(&["doc", "folder", "add", "Docs", "summary.md"]),
    Run(&["doc", "folder", "add", "Docs", "_x"]),
    Run(&["doc", "folder", "add", "Docs", " "]),
    Run(&["doc", "folder", "list", "Docs"]),
    Run(&["doc", "write", "Docs", "in.md", "{out}/summary.md", "--folder", "2026"]),
    Run(&["doc", "write", "Docs", "in.md", "{out}/summary.md", "--folder", "Other", "--overwrite"]),
    Run(&["doc", "add", "Docs", "{out}/draft.svg", "--folder", "Contracts/Old"]),
    // Links: a file of the node marked as a document, and an attachment marked as one.
    Mkdir("{root}/Docs/Papers"),
    Write("{root}/Docs/Papers/offer v1.pdf", "v1"),
    Write("{root}/Docs/Papers/offer v2.pdf", "v2"),
    Run(&["file", "mark", "Docs", "Papers", "--as", "document"]),
    Mkdir("{root}/Docs/_emails/m1/attachments"),
    Write(
        "{root}/Docs/_emails/m1/email.json",
        "{\"key\": \"k7\", \"subject\": \"Offer\", \"sent\": \"2026-02-03T08:00:00Z\", \"attachments\": [{\"name\": \"offer v3.pdf\", \"file\": \"attachments/offer v3.pdf\", \"document\": true}]}",
    ),
    Write("{root}/Docs/_emails/m1/body.md", "# Offer\n\n- From: a\n- Attachments: [offer v3.pdf](attachments/offer%20v3.pdf)\n\n---\n\ntext\n"),
    Write("{root}/Docs/_emails/m1/attachments/offer v3.pdf", "v3"),
    Run(&["doc", "list", "Docs"]),
    Run(&["doc", "write", "Docs", "offer v3.pdf", "{out}/summary.md", "--overwrite"]),
    Run(&["doc", "write", "Docs", "Papers/offer v1.pdf", "{out}/summary.md", "--overwrite"]),
    Run(&["doc", "move", "Docs", "summary.md"]),
    Run(&["doc", "move", "Docs", "summary.md", "--to", "Other", "--out"]),
    Run(&["doc", "move", "Docs", "summary.md", "--to", "Missing"]),
    Run(&["doc", "move", "Docs", "summary.md", "offer v1", "offer v3", "{root}/Docs/_documents/report.pdf", "summary.md", "--to", "2026"]),
    Run(&["doc", "move", "Docs", "summary.md", "--to", "Contracts/2026"]),
    Run(&["doc", "move", "Docs", "in.md", "--to", "2026"]),
    Run(&["doc", "write", "Docs", "in.md", "{out}/single.txt"]),
    Run(&["doc", "move", "Docs", "in.md", "offer v1", "--out"]),
    Run(&["doc", "list", "Docs"]),
    Run(&["doc", "folder", "list", "Docs"]),
    Run(&["annotate", "Docs", "_documents/Contracts/2026/summary.md", "the summary"]),
    Run(&["annotate", "Docs", "Papers/offer v2.pdf", "second"]),
    Run(&["doc", "archive", "Docs", "summary.md", "offer v1", "{root}/Docs/_emails/m1/attachments/offer v3.pdf"]),
    Run(&["doc", "archive", "Docs", "{root}/Docs/nothing.pdf"]),
    Run(&["doc", "unarchive", "Docs", "offer v1"]),
    Run(&["doc", "version", "list", "Docs"]),
    Run(&["doc", "version", "link", "Docs", "offer v1"]),
    Run(&["doc", "version", "link", "Docs", "offer v1", "offer v1"]),
    Run(&["doc", "version", "link", "Docs", "offer v1", "offer v3"]),
    Run(&["doc", "version", "link", "Docs", "offer v1", "offer v2"]),
    Run(&["doc", "version", "link", "Docs", "offer v3", "offer v1"]),
    Run(&["doc", "version", "link", "Docs", "report.pdf", "report 2.pdf"]),
    Run(&["doc", "version", "link", "Docs", "offer v3", "report.pdf"]),
    Run(&["doc", "version", "link", "Docs", "summary.md", "report 2.pdf"]),
    Run(&["doc", "version", "list", "Docs"]),
    Run(&["doc", "list", "Docs"]),
    Run(&["doc", "version", "unlink", "Docs", "offer v2", "summary.md"]),
    Run(&["doc", "version", "list", "Docs"]),
    Run(&["doc", "rename", "Docs", "summary.md", "Σύνοψη"]),
    Run(&["doc", "rename", "Docs", "Σύνοψη", "Σύνοψη.md"]),
    Run(&["doc", "rename", "Docs", "Σύνοψη", "report.pdf"]),
    Run(&["doc", "rename", "Docs", "Σύνοψη", "a/b"]),
    Run(&["doc", "rename", "Docs", "offer v1", "x"]),
    Run(&["doc", "rename", "Docs", "offer v3", "x"]),
    Run(&["doc", "rename", "Docs", "report.pdf", "Final Report"]),
    Run(&["doc", "folder", "rename", "Docs", "2026", "2027"]),
    Run(&["doc", "folder", "rename", "Docs", "2027", "2027"]),
    Run(&["doc", "folder", "rename", "Docs", "2027", "Old"]),
    Run(&["doc", "folder", "rename", "Docs", "Contracts", "Agreements"]),
    Run(&["doc", "folder", "rename", "Docs", "Nothing", "x"]),
    Run(&["doc", "list", "Docs"]),
    Run(&["node", "show", "Docs"]),
    Write("{root}/Docs/_documents/Σύνοψη 2.md", "clash"),
    Run(&["doc", "move", "Docs", "Σύνοψη 2", "--to", "Agreements"]),
    Write("{root}/Docs/_documents/Agreements/2027/.DS_Store", "x"),
    Run(&["doc", "folder", "remove", "Docs", "Agreements/2027"]),
    Run(&["doc", "folder", "remove", "Docs", "Agreements"]),
    Run(&["doc", "folder", "remove", "Docs", "Agreements"]),
    Run(&["doc", "folder", "list", "Docs"]),
    Run(&["doc", "list", "Docs", "--recursive"]),
    Run(&["doc", "list", "/", "--recursive"]),
    Run(&["doc", "remove", "Docs", "Σύνοψη.md"]),
    Run(&["doc", "remove", "Docs", "Σύνοψη.md", "offer v2", "Σύνοψη.md"]),
    Run(&["doc", "remove", "Docs", "Σύνοψη.md", "--confirm"]),
    Run(&["doc", "remove", "Docs", "offer v2", "offer v3", "Final Report", "--confirm"]),
    Run(&["doc", "remove", "Docs", "nothing", "--confirm"]),
    Run(&["doc", "list", "Docs"]),
    Run(&["doc", "version", "list", "Docs"]),
    Run(&["trash", "restore", "offer v3.pdf"]),
    // The trash: what was removed is listed, comes back, and is erased only with a yes.
    Run(&["trash", "list"]),
    Run(&["trash", "restore", "nothing"]),
    Run(&["trash", "restore"]),
    Run(&["trash", "delete", "nothing", "--confirm"]),
    Run(&["trash", "empty", "--older-than", "x"]),
    Run(&["trash", "empty", "--older-than", "-1"]),
    Run(&["trash", "empty", "--older-than", "400", "--confirm"]),
    Run(&["trash", "empty"]),
    // An item of the trash that the tool did not record, one it stamped before it kept an index, and a
    // removed attachment that goes back to its email.
    Mkdir("{root}/.trash/2026-01-02T03-04-05-678Z-Old Folder/inner"),
    Write("{root}/.trash/2026-01-02T03-04-05-678Z-Old Folder/inner/a.txt", "12345"),
    Write("{root}/.trash/2025-01-02T03-04-05-678Z-old.txt", "1"),
    Write("{root}/.trash/loose.txt", "123"),
    Write("{root}/.trash/.index.json.bak", "x"),
    Run(&["trash", "list"]),
    Run(&["trash", "restore", "loose.txt"]),
    Run(&["trash", "restore", "loose.txt", "--to", "relative"]),
    Run(&["trash", "restore", "loose.txt", "--to", "{root}/none"]),
    Run(&["trash", "restore", "loose.txt", "--to", "{root}/2 things"]),
    Run(&["trash", "restore", "2026-01-02T03-04-05-678Z-Old Folder", "--to", "{root}"]),
    Run(&["trash", "restore", "{root}/.trash/2025-01-02T03-04-05-678Z-old.txt", "--to", "{root}"]),
    Run(&["trash", "restore", "{root}/.trash/2025-01-02T03-04-05-678Z-old.txt", "--to", "{root}"]),
    Write("{root}/.trash/2025-01-02T03-04-05-678Z-old.txt", "1"),
    Run(&["trash", "restore", "2025-01-02T03-04-05-678Z-old.txt", "--to", "{root}"]),
    Run(&["trash", "empty", "--older-than", "30"]),
    Run(&["trash", "empty", "--older-than", "30", "--confirm"]),
    Run(&["trash", "list"]),
    Mkdir("{root}/2 things/_emails/m1/attachments"),
    Write(
        "{root}/2 things/_emails/m1/email.json",
        "{\"key\": \"k\", \"subject\": \"s\", \"attachments\": [{\"name\": \"α b.pdf\", \"removedFile\": \"attachments/α b.pdf\"}, {\"name\": \"kept.txt\", \"file\": \"attachments/kept.txt\"}]}",
    ),
    Write("{root}/2 things/_emails/m1/body.md", "# s\n\n- From: a\n- Attachments: [kept.txt](attachments/kept.txt)\n\n---\n\ntext\n"),
    Write("{root}/2 things/_emails/m1/attachments/kept.txt", "k"),
    Write("{root}/.trash/α b.pdf", "pdf"),
    Run(&["trash", "restore", "α b.pdf", "--to", "{root}/2 things/_emails/m1/attachments"]),
    Run(&["trash", "delete", "nothing", "nothing"]),
    // What this program does not know, it keeps, where it was.
    Write(
        "{root}/2 things/node.json",
        "{\n  \"future\": {\"b\": 1, \"a\": [1, 2.5, \"τρία\"]},\n  \"title\": \"2 things\",\n  \"id\": \"aaaaaaaa\",\n  \"kind\": \"topic\",\n  \"created\": \"2026-01-01T00:00:00.000Z\",\n  \"updated\": \"2026-01-01T00:00:00.000Z\",\n  \"later\": null\n}\n",
    ),
    Run(&["node", "set", "2 things", "--tag", "kept"]),
    Run(&["node", "show", "@aaaaaaaa"]),
    // What a node holds: documents (written, marked files, marked attachments), saved emails, links to meetings.
    Mkdir("{root}/éclair/_documents/Sub"),
    Write("{root}/éclair/_documents/b.md", "b"),
    Write("{root}/éclair/_documents/Sub/a.txt", "aa"),
    Write("{root}/éclair/_documents/.skipped", "x"),
    Mkdir("{root}/éclair/_meetings"),
    Write("{root}/éclair/_meetings/rec-2.json", "{\"stem\": \"s\", \"folder\": \"f\", \"title\": \"Συνάντηση\", \"date\": \"2026-01-02\", \"added\": \"x\"}"),
    Write("{root}/éclair/_meetings/rec-1.json", "{\"stem\": \"s1\", \"folder\": \"f1\", \"title\": \"First\", \"date\": \"2026-01-01\", \"note\": \"n\", \"added\": \"x\"}"),
    Mkdir("{root}/éclair/_emails/e1/attachments"),
    Mkdir("{root}/éclair/_emails/broken"),
    Write(
        "{root}/éclair/_emails/e1/email.json",
        "{\"key\": \"k1\", \"subject\": \"Προσφορά\", \"from\": {\"name\": \"A\", \"address\": \"a@example.com\"}, \"sent\": \"2026-01-03T09:00:00Z\", \"attachments\": [{\"name\": \"offer.pdf\", \"file\": \"attachments/offer.pdf\", \"document\": true}, {\"name\": \"gone.pdf\"}, {\"name\": \"plan.xlsx\", \"file\": \"attachments/plan.xlsx\"}]}",
    ),
    Write("{root}/éclair/_emails/e1/attachments/offer.pdf", "pdf"),
    Write("{root}/éclair/_emails/e1/attachments/plan.xlsx", "xlsx"),
    Mkdir("{root}/éclair/Docs/Deeper"),
    Write("{root}/éclair/Docs/c.pdf", "c"),
    Write("{root}/éclair/Docs/Deeper/d.pdf", "d"),
    Write("{root}/éclair/Docs/~$lock.docx", "x"),
    Write("{root}/éclair/loose.txt", "x"),
    Write("{root}/éclair/marked.txt", "x"),
    Write(
        "{root}/éclair/node.json",
        "{\"id\": \"bbbbbbbb\", \"kind\": \"topic\", \"title\": \"éclair\", \"tags\": [], \"created\": \"2026-01-01T00:00:00.000Z\", \"updated\": \"2026-01-01T00:00:00.000Z\", \"refs\": [], \"files\": {\"Docs\": \"document\", \"marked.txt\": \"document\", \"Docs/Deeper\": \"meeting\"}, \"mailChecked\": \"2026-01-04T00:00:00.000Z\", \"mailboxFolder\": \"Inbox/X\"}",
    ),
    Run(&["tree", "--json"]),
    Run(&["tree"]),
    Run(&["node", "show", "éclair"]),
    Run(&["trash", "list"]),
    Run(&["trash", "empty", "--confirm"]),
    Run(&["trash", "list"]),
    // The frame of the command line.
    Run(&["nothing"]),
    Run(&["node", "nothing"]),
    Run(&["tree", "--confirm"]),
    Run(&["tree", "--nothing"]),
    Run(&["tree", "--depth"]),
    Run(&["tree", "a", "b"]),
    Run(&["--version"]),
    Run(&["-V"]),
    Run(&[]),
    Run(&["--help"]),
    Run(&["-h"]),
    Run(&["node", "add", "--help"]),
    // Mail, against the stand-in mail command (upstream's own, of its tests).
    Run(&["node", "add", "/", "Mail", "--kind", "project"]),
    Run(&["node", "add", "Mail", "Sub", "--kind", "topic"]),
    Run(&["node", "add", "Mail", "Other", "--kind", "topic"]),
    Write("{root}/Mail/notes.txt", "a file of the node"),
    NoMail(&["email", "search", "Προσφορά"]),
    NoMail(&["email", "list", "Mail"]),
    NoMail(&["mail", "show", "nowhere", "d1"]),
    NoMail(&["mailbox", "move", "x", "--to", "y"]),
    Run(&["email", "search", "Προσφορά"]),
    Run(&["email", "search", "Προσφορά", "--top", "2"]),
    Run(&["email", "search", "Προσφορά", "--top", "0"]),
    Run(&["email", "search", "Προσφορά", "--top", "5001"]),
    Run(&["email", "search", "Προσφορά", "--top", "x"]),
    Run(&["email", "search", "Προσφορά", "--top", "07"]),
    Run(&["email", "search", "Προσφορά", "--after", "2026-13-01"]),
    Run(&["email", "search", "Προσφορά", "--after", "2026-11-03"]),
    Run(&["email", "search", "Προσφορά", "--after", "2026-11-04"]),
    Run(&["email", "search", "nothing-matches"]),
    Run(&["email", "search", "Προσφορά", "--not-in", "nowhere"]),
    Run(&["email", "peek", "m1"]),
    Run(&["email", "peek", "nope"]),
    Run(&["email", "folders"]),
    Run(&["email", "folders", "--match", "ARCH  προτ"]),
    Run(&["email", "folders", "--match", "nothing"]),
    Run(&["email", "add", "Mail", "m1", "--note", "η αρχική προσφορά"]),
    Run(&["email", "add", "Mail", "m1"]),
    Run(&["email", "add", "Mail", "m2", "--no-attachments", "--attachment", "x"]),
    Run(&["email", "add", "Mail/Sub", "m1", "--attachment", "nope"]),
    Run(&["email", "add", "Mail", "nope"]),
    Run(&["email", "add", "nowhere", "m1"]),
    Run(&["email", "add", "Mail/Sub", "m2", "--thread", "--no-attachments"]),
    Run(&["email", "add", "Mail/Sub", "m1", "--attachment", "PLAN.xlsx", "--note", ""]),
    Run(&["email", "add", "Mail/Sub", "m1", "--attachment", "a1"]),
    Run(&["email", "list", "Mail"]),
    Run(&["email", "list", "Mail", "--recursive", "--preview"]),
    Run(&["email", "list", "/"]),
    Run(&["email", "list", "/", "--recursive"]),
    Run(&["email", "show", "Mail", "προσφορα"]),
    Run(&["email", "show", "Mail", "478e6fdafe"]),
    Run(&["email", "show", "Mail", "nothing"]),
    Run(&["email", "show", "Mail/Sub", "φάση"]),
    Run(&["email", "search", "Προσφορά", "--not-in", "Mail/Sub"]),
    Run(&["email", "search", "Προσφορά", "--not-in", "Mail/Other"]),
    Run(&["email", "peek", "m2"]),
    Run(&["email", "hide", "Mail", "nothing-like-it"]),
    Run(&["email", "hide", "Mail", "478e6fdafe"]),
    Run(&["email", "list", "Mail"]),
    Run(&["email", "unhide", "Mail", "προσφορά"]),
    Run(&["email", "hide", "Mail"]),
    // The user's folders for emails and attachments.
    Run(&["email", "folder", "list", "Mail"]),
    Run(&["email", "folder", "add", "Mail", " Offers "]),
    Run(&["email", "folder", "add", "Mail", "offers"]),
    Run(&["email", "folder", "add", "Mail", "a/b"]),
    Run(&["email", "folder", "add", "Mail", " "]),
    Run(&["email", "folder", "add", "Mail", "Second"]),
    Run(&["email", "move", "Mail", "478e6fdafe", "--to", "OFFERS"]),
    Run(&["email", "move", "Mail", "478e6fdafe"]),
    Run(&["email", "move", "Mail", "478e6fdafe", "--to", "x", "--out"]),
    Run(&["email", "move", "Mail", "478e6fdafe", "--to", "nope"]),
    Run(&["attachment", "move", "Mail", "_emails/2026-11-02-0915-Προσφορά- φάση 1-478e6fdafe/attachments/offer.pdf", "--to", "second"]),
    Run(&["attachment", "move", "Mail", "{root}/Mail/_emails/2026-11-02-0915-Προσφορά- φάση 1-478e6fdafe/attachments/plan.xlsx", "--out"]),
    Run(&["attachment", "move", "Mail", "_emails/2026-11-02-0915-Προσφορά- φάση 1-478e6fdafe/attachments/offer.pdf"]),
    Run(&["attachment", "move", "Mail", "nope.pdf", "--out"]),
    Run(&["email", "folder", "list", "Mail"]),
    Run(&["attachment", "list", "Mail"]),
    Run(&["email", "folder", "rename", "Mail", "second", "Third"]),
    Run(&["email", "folder", "rename", "Mail", "Third", "offers"]),
    Run(&["email", "folder", "rename", "Mail", "nope", "x"]),
    Run(&["email", "show", "Mail", "478e6fdafe"]),
    Run(&["attachment", "move", "Mail", "_emails/2026-11-02-0915-Προσφορά- φάση 1-478e6fdafe/attachments/plan.xlsx", "--with-email"]),
    Run(&["email", "folder", "remove", "Mail", "Third"]),
    Run(&["email", "move", "Mail", "478e6fdafe", "--out"]),
    Run(&["email", "folder", "remove", "Mail", "Offers"]),
    Run(&["email", "folder", "remove", "Mail", "Offers"]),
    Run(&["node", "show", "Mail"]),
    // Attachments: lists, marks, History, the review, the trash.
    Run(&["attachment", "list", "Mail", "--recursive"]),
    Run(&["attachment", "list", "/"]),
    Run(&["attachment", "mark", "Mail", "_emails/2026-11-02-0915-Προσφορά- φάση 1-478e6fdafe/attachments/offer.pdf", "--as", "document"]),
    Run(&["attachment", "mark", "Mail", "_emails/2026-11-02-0915-Προσφορά- φάση 1-478e6fdafe/attachments/offer.pdf", "--as", "x"]),
    Run(&["attachment", "mark", "nowhere", "_emails/2026-11-02-0915-Προσφορά- φάση 1-478e6fdafe/attachments/offer.pdf"]),
    Run(&["doc", "list", "Mail"]),
    Run(&["annotate", "Mail", "_emails/2026-11-02-0915-Προσφορά- φάση 1-478e6fdafe/attachments/offer.pdf", "the signed one"]),
    Run(&["email", "list", "Mail"]),
    Run(&["attachment", "list", "Mail"]),
    Run(&["attachment", "review", "Mail"]),
    Run(&["attachment", "review", "Mail", "--recursive"]),
    Run(&["email", "add", "Mail", "m2"]),
    Write("{root}/Mail/_emails/2026-11-02-0915-Προσφορά- φάση 1-478e6fdafe/attachments/offer v2.pdf", "another"),
    Run(&["attachment", "archive", "Mail", "_emails/2026-11-02-0915-Προσφορά- φάση 1-478e6fdafe/attachments/plan.xlsx", "_emails/2026-11-02-0915-Προσφορά- φάση 1-478e6fdafe/attachments/plan.xlsx"]),
    Run(&["attachment", "archive", "Mail", "nope"]),
    Run(&["attachment", "list", "Mail"]),
    Run(&["attachment", "unarchive", "Mail", "_emails/2026-11-02-0915-Προσφορά- φάση 1-478e6fdafe/attachments/plan.xlsx"]),
    Run(&["attachment", "keep", "Mail", "_emails/2026-11-02-0915-Προσφορά- φάση 1-478e6fdafe/attachments/offer.pdf"]),
    Run(&["attachment", "mark", "Mail", "_emails/2026-11-02-0915-Προσφορά- φάση 1-478e6fdafe/attachments/offer.pdf", "--as", "none"]),
    Run(&["attachment", "remove", "Mail", "_emails/2026-11-02-0915-Προσφορά- φάση 1-478e6fdafe/attachments/plan.xlsx"]),
    Run(&["attachment", "remove", "Mail", "_emails/2026-11-02-0915-Προσφορά- φάση 1-478e6fdafe/attachments/plan.xlsx", "--confirm"]),
    Run(&["attachment", "remove", "Mail", "_emails/2026-11-02-0915-Προσφορά- φάση 1-478e6fdafe/attachments/plan.xlsx", "--confirm"]),
    Run(&["email", "show", "Mail", "478e6fdafe"]),
    Run(&["email", "add", "Mail", "m1"]),
    Run(&["email", "add", "Mail", "m1", "--attachment", "plan.xlsx"]),
    Run(&["email", "show", "Mail", "478e6fdafe"]),
    // The review of attachments: copies, older files of the same name, similar names.
    Run(&["node", "add", "/", "Review", "--kind", "project"]),
    Mkdir("{root}/Review/_emails/e1/attachments"),
    Write("{root}/Review/_emails/e1/email.json", "{\"key\": \"e1\", \"messageId\": \"x-e1\", \"conversationId\": \"c9\", \"subject\": \"First\", \"from\": null, \"to\": [], \"cc\": [], \"sent\": \"2026-01-01T10:00:00Z\", \"received\": null, \"webLink\": null, \"protected\": false, \"attachments\": [{\"name\": \"report.pdf\", \"size\": 4, \"contentType\": null, \"kind\": null, \"file\": \"attachments/report.pdf\"}, {\"name\": \"plan v1.docx\", \"size\": 3, \"contentType\": null, \"kind\": null, \"file\": \"attachments/plan v1.docx\"}, {\"name\": \"budget.xlsx\", \"size\": 4, \"contentType\": null, \"kind\": null, \"file\": \"attachments/budget.xlsx\"}, {\"name\": \"ab.txt\", \"size\": 2, \"contentType\": null, \"kind\": null, \"file\": \"attachments/ab.txt\"}], \"added\": \"2026-01-02T00:00:00.000Z\"}"),
    Write("{root}/Review/_emails/e1/attachments/report.pdf", "same"),
    Write("{root}/Review/_emails/e1/attachments/plan v1.docx", "one"),
    Write("{root}/Review/_emails/e1/attachments/budget.xlsx", "old!"),
    Write("{root}/Review/_emails/e1/attachments/ab.txt", "zz"),
    Mkdir("{root}/Review/_emails/e2/attachments"),
    Write("{root}/Review/_emails/e2/email.json", "{\"key\": \"e2\", \"messageId\": \"x-e2\", \"conversationId\": \"c9\", \"subject\": \"Second\", \"from\": null, \"to\": [], \"cc\": [], \"sent\": \"2026-02-01T10:00:00Z\", \"received\": null, \"webLink\": null, \"protected\": false, \"attachments\": [{\"name\": \"report.pdf\", \"size\": 4, \"contentType\": null, \"kind\": null, \"file\": \"attachments/report.pdf\"}, {\"name\": \"plan_v2.docx\", \"size\": 4, \"contentType\": null, \"kind\": null, \"file\": \"attachments/plan_v2.docx\"}, {\"name\": \"budget.xlsx\", \"size\": 5, \"contentType\": null, \"kind\": null, \"file\": \"attachments/budget.xlsx\"}, {\"name\": \"Report (1).PDF\", \"size\": 5, \"contentType\": null, \"kind\": null, \"file\": \"attachments/Report (1).PDF\"}], \"added\": \"2026-02-02T00:00:00.000Z\"}"),
    Write("{root}/Review/_emails/e2/attachments/report.pdf", "same"),
    Write("{root}/Review/_emails/e2/attachments/plan_v2.docx", "two2"),
    Write("{root}/Review/_emails/e2/attachments/budget.xlsx", "new!!"),
    Write("{root}/Review/_emails/e2/attachments/Report (1).PDF", "other"),
    Mkdir("{root}/Review/_emails/e3/attachments"),
    Write("{root}/Review/_emails/e3/email.json", "{\"key\": \"e3\", \"messageId\": \"x-e3\", \"conversationId\": null, \"subject\": \"Third\", \"from\": null, \"to\": [], \"cc\": [], \"sent\": \"2026-03-01T10:00:00Z\", \"received\": null, \"webLink\": null, \"protected\": false, \"attachments\": [{\"name\": \"budget.xlsx\", \"size\": 6, \"contentType\": null, \"kind\": null, \"file\": \"attachments/budget.xlsx\"}, {\"name\": \"plan - FINAL.docx\", \"size\": 5, \"contentType\": null, \"kind\": null, \"file\": \"attachments/plan - FINAL.docx\"}, {\"name\": \"ab (2).txt\", \"size\": 2, \"contentType\": null, \"kind\": null, \"file\": \"attachments/ab (2).txt\"}, {\"name\": \"report copy.pdf\", \"size\": 4, \"contentType\": null, \"kind\": null, \"file\": \"attachments/report copy.pdf\"}], \"added\": \"2026-03-02T00:00:00.000Z\"}"),
    Write("{root}/Review/_emails/e3/attachments/budget.xlsx", "newest"),
    Write("{root}/Review/_emails/e3/attachments/plan - FINAL.docx", "three"),
    Write("{root}/Review/_emails/e3/attachments/ab (2).txt", "yy"),
    Write("{root}/Review/_emails/e3/attachments/report copy.pdf", "same"),
    Run(&["attachment", "review", "Review"]),
    Run(&["attachment", "review", "/"]),
    Run(&["attachment", "mark", "Review", "_emails/e1/attachments/budget.xlsx", "--as", "document"]),
    Run(&["attachment", "keep", "Review", "_emails/e2/attachments/budget.xlsx"]),
    Run(&["attachment", "archive", "Review", "_emails/e1/attachments/report.pdf"]),
    Run(&["attachment", "move", "Review", "_emails/e1/attachments/plan v1.docx", "--out"]),
    Run(&["attachment", "review", "Review"]),
    Run(&["attachment", "unarchive", "Review", "_emails/e1/attachments/report.pdf"]),
    Run(&["attachment", "review", "Review"]),
    Run(&["attachment", "list", "Review"]),
    Run(&["email", "list", "Review", "--preview"]),
    Run(&["email", "show", "Review", "e2"]),
    Run(&["email", "disclaimers", "Review", "e1"]),
    Run(&["email", "show", "Review", "ir"]),
    // Disclaimers: found in a text, removed, put back.
    Write("{root}/Mail/_emails/2026-11-02-0915-Προσφορά- φάση 1-478e6fdafe/body.md", "# Subject\n\n- From: A\n\n---\n\nCAUTION: This is an external email. Do not click links.\n\nHello there,\nplease see the offer.\n\n> On Monday someone wrote:\n> older text\n\n________________________________\nThis e-mail is confidential and intended only for the addressee. If you are not the intended recipient, notify the sender and delete it.\nThe bank does not accept any liability for viruses.\n\n+=====================+\nΤο μήνυμα αυτό είναι εμπιστευτικό και απευθύνεται μόνο στον παραλήπτη του.\n+=====================+\n\nΤο μήνυμα προέρχεται από εκτός του οργανισμού\nThis message came from outside the bank\r\nFrom: someone else\n\nPlease consider the environment before printing this email.\n"),
    Run(&["email", "disclaimers", "Mail", "478e6fdafe"]),
    Run(&["email", "list", "Mail", "--preview"]),
    Run(&["email", "clean", "Mail", "478e6fdafe", "--hash", "000000000000", "--lines", "6-6"]),
    Run(&["email", "clean", "Mail", "478e6fdafe", "--hash", "{hash}", "--lines", "x"]),
    Run(&["email", "clean", "Mail", "478e6fdafe", "--hash", "{hash}", "--lines", "2-3"]),
    Run(&["email", "clean", "Mail", "478e6fdafe", "--hash", "{hash}", "--lines", "6-900"]),
    Run(&["email", "clean", "Mail", "478e6fdafe", "--hash", "{hash}"]),
    Run(&["email", "clean", "Mail", "478e6fdafe", "--restore", "--hash", "x"]),
    Run(&["email", "clean", "Mail", "478e6fdafe", "--restore"]),
    Run(&["email", "clean", "Mail", "478e6fdafe", "--hash", "{hash}", "--lines", "6-6", "--lines", "14-21"]),
    Run(&["email", "show", "Mail", "478e6fdafe"]),
    Run(&["email", "add", "Mail", "m1"]),
    Run(&["email", "disclaimers", "Mail", "478e6fdafe", "604b99d1a0"]),
    Run(&["email", "clean", "Mail", "478e6fdafe", "--restore"]),
    Run(&["email", "clean", "Mail", "478e6fdafe", "--restore"]),
    Run(&["email", "disclaimers", "Mail", "478e6fdafe"]),
    RunWith(&["email", "clean", "Mail", "--plan", "-"], "not json"),
    RunWith(&["email", "clean", "Mail", "--plan", "-"], "[{\"email\": \"478e6fdafe\", \"hash\": \"x\", \"lines\": []}]"),
    RunWith(&["email", "clean", "Mail", "--plan", "-"], "[{\"email\": \"478e6fdafe\", \"hash\": \"x\", \"lines\": [\"6-6\"]}, {\"email\": \"478e6fdafe\", \"hash\": \"x\", \"lines\": [\"6-6\"]}]"),
    RunWith(&["email", "clean", "Mail", "--plan", "-"], "[{\"email\": \"nope\", \"hash\": \"x\", \"lines\": [\"6-6\"]}]"),
    Run(&["email", "clean", "Mail", "--plan", "x"]),
    // When the node's mail was last brought up to date.
    Run(&["email", "checked", "Mail"]),
    Run(&["email", "checked", "Mail", "--at", "2999-01-01"]),
    Run(&["email", "checked", "Mail", "--at", "yesterday"]),
    Run(&["email", "checked", "Mail", "--at", "2026-11-02T10"]),
    Zone("Europe/Athens"),
    Exact(&["email", "checked", "Mail/Other", "--at", "2026-11-02T10:00:00Z"]),
    Exact(&["email", "checked", "Mail/Other", "--at", "2026-11-02"]),
    Exact(&["email", "checked", "Mail/Other", "--at", "2026-11-02T10:00"]),
    Exact(&["email", "checked", "Mail/Other", "--at", "2026-07-02 10:00:30"]),
    Exact(&["email", "checked", "Mail/Other", "--at", "2026-11-02T10:00:30.5+05:30"]),
    Exact(&["email", "checked", "Mail/Other", "--at", "2026-11-02T10:00:00.25Z"]),
    Zone("UTC"),
    // Writing and sending, before anything moves in the mailbox.
    RunWith(&["doc", "write", "Mail", "memo.md", "-"], "a memo"),
    Run(&["doc", "mail", "Mail", "memo.md", "--recipient", "z@example.com"]),
    Run(&["doc", "mail", "Mail", "memo.md", "{root}/Mail/_documents/memo.md", "--subject", "Two", "--no-open"]),
    Run(&["doc", "mail", "Mail", "nope"]),
    Run(&["doc", "mail", "Mail", "{root}/Mail/notes.txt"]),
    Run(&["mail", "list", "Mail"]),
    Run(&["mail", "draft", "Mail"]),
    Run(&["mail", "draft", "Mail", "--reply", "x", "--forward", "y"]),
    Run(&["mail", "draft", "Mail", "--subject", "Hello", "--recipient", "a@example.com", "--body", "The text of the email."]),
    RunWith(&["mail", "draft", "Mail", "--subject", "From stdin", "--body", "-", "--attach", "memo.md", "--attach", "notes.txt", "--attach", "478e6fdafe/offer.pdf", "--open"], "first line\n\nsecond paragraph\n"),
    Run(&["mail", "draft", "Mail", "--subject", "x", "--attach", "/etc/hosts"]),
    Run(&["mail", "draft", "Mail", "--subject", "x", "--attach", "../Sub/node.json"]),
    Run(&["mail", "draft", "Mail", "--subject", "x", "--attach", "{out}"]),
    Run(&["mail", "draft", "Mail", "--reply", "478e6fdafe", "--body", "Thank you."]),
    Run(&["mail", "draft", "Mail", "--reply-all", "m2", "--cc", "c@example.com"]),
    Run(&["mail", "draft", "Mail", "--forward", "m1", "--recipient", "b@example.com", "--bcc", "hidden@example.com"]),
    Run(&["mail", "draft", "Mail", "--forward", "nope"]),
    Run(&["mail", "list", "Mail"]),
    Run(&["mail", "show", "Mail", "d3"]),
    Run(&["mail", "show", "Mail", "d1"]),
    Run(&["mail", "show", "Mail/Sub", "d3"]),
    Run(&["mail", "update", "Mail", "d3"]),
    Run(&["mail", "update", "Mail", "d3", "--subject", "Hello again", "--cc", "c@example.com", "--attach", "memo.md"]),
    RunWith(&["mail", "update", "Mail", "d3", "--body", "-"], "changed text"),
    Run(&["mail", "update", "Mail", "d4", "--detach", "notes.txt"]),
    Run(&["mail", "update", "Mail", "nope", "--subject", "x"]),
    Run(&["mail", "open", "Mail", "d3"]),
    Run(&["mail", "open", "Mail", "nope"]),
    Run(&["mail", "send", "Mail", "d3"]),
    Run(&["mail", "send", "Mail", "d3", "--confirm"]),
    Run(&["mail", "send", "Mail", "d3", "--confirm", "--hash", "0000000000000000"]),
    Run(&["mail", "send", "Mail", "d1", "--confirm", "--hash", "x"]),
    Run(&["mail", "show", "Mail", "d3"]),
    Run(&["mail", "update", "Mail", "d3", "--recipient", "other@example.com"]),
    Run(&["mail", "send", "Mail", "d3", "--confirm", "--hash", "{hash}"]),
    Run(&["mail", "show", "Mail", "d3"]),
    Run(&["mail", "send", "Mail", "d3", "--confirm", "--hash", "{hash}"]),
    Run(&["mail", "send", "Mail", "d3", "--confirm", "--hash", "{hash}"]),
    Run(&["mail", "show", "Mail", "d3"]),
    Run(&["mail", "update", "Mail", "d3", "--subject", "too late"]),
    Run(&["mail", "open", "Mail", "d3"]),
    Run(&["mail", "list", "Mail"]),
    Run(&["node", "show", "Mail"]),
    // A node's folder in the mailbox; gathering its emails there; collecting what is there.
    Run(&["email", "inbox", "Mail"]),
    Run(&["email", "inbox", "Mail", "--open"]),
    Run(&["email", "inbox", "Mail", "--set", "x", "--clear"]),
    Run(&["email", "inbox", "Mail", "--set", "nope"]),
    Run(&["email", "inbox", "Mail", "--set", " / "]),
    Run(&["email", "gather", "Mail"]),
    Run(&["email", "collect", "Mail"]),
    Run(&["email", "inbox", "Mail", "--set", "inbox/project x/", "--open"]),
    Run(&["email", "inbox", "Mail"]),
    Run(&["email", "gather", "Mail"]),
    Run(&["email", "gather", "Mail", "--only", "nope", "--only", "478e6fdafe"]),
    Run(&["email", "gather", "Mail", "--confirm", "--only", "478e6fdafe", "--progress"]),
    Run(&["email", "gather", "Mail", "--progress"]),
    Run(&["email", "gather", "Mail", "--confirm"]),
    Run(&["email", "gather", "Mail", "--confirm"]),
    Run(&["email", "list", "Mail"]),
    Run(&["email", "inbox", "Mail/Sub", "--set", "Archive/Πρόταση"]),
    Run(&["email", "gather", "Mail/Sub", "--progress"]),
    Run(&["email", "gather", "Mail/Sub", "--confirm", "--only", "604b99d1a0"]),
    Run(&["email", "gather", "Mail/Sub"]),
    Run(&["email", "list", "Mail/Sub"]),
    Run(&["email", "inbox", "Mail/Other", "--set", "Archive/Πρόταση"]),
    Run(&["email", "collect", "Mail/Other", "--progress"]),
    Run(&["email", "collect", "Mail/Other", "--confirm", "--no-attachments", "--progress"]),
    Run(&["email", "collect", "Mail/Other", "--confirm"]),
    Run(&["email", "list", "Mail/Other"]),
    Run(&["email", "collect", "Mail"]),
    Run(&["email", "inbox", "Mail/Other", "--clear"]),
    Run(&["email", "inbox", "Mail/Other", "--clear", "--open"]),
    Run(&["email", "remove", "Mail/Other", "604b99d1a0"]),
    Run(&["email", "remove", "Mail/Other", "604b99d1a0", "--confirm"]),
    Run(&["email", "remove", "Mail/Other", "604b99d1a0", "--confirm"]),
    // Folders of the mailbox: made, moved, renamed; never deleted.
    Run(&["mailbox", "mkdir", "Inbox/Project X/New/Deeper"]),
    Run(&["mailbox", "mkdir", "inbox / project x / new"]),
    Run(&["mailbox", "mkdir", "Nope/x"]),
    Run(&["mailbox", "mkdir", "Διαγραμμένα/Old/x"]),
    Run(&["mailbox", "mkdir", " / "]),
    Run(&["mailbox", "mkdir", "Solo"]),
    Run(&["email", "folders"]),
    Run(&["mailbox", "move", "Inbox/Project X"]),
    Run(&["mailbox", "move", "Inbox/Project X", "--to", "Archive", "--top-level"]),
    Run(&["mailbox", "move", "Inbox/Project X", "--to", "Archive"]),
    Run(&["mailbox", "move", "Inbox", "--to", "Archive"]),
    Run(&["mailbox", "move", "Inbox/Project X", "--to", "Inbox/Project X/New"]),
    Run(&["mailbox", "move", "Inbox/Project X", "--to", "Διαγραμμένα"]),
    Run(&["mailbox", "move", "Διαγραμμένα/Old", "--top-level"]),
    Run(&["mailbox", "move", "Inbox/Project X", "--to", "Inbox"]),
    Run(&["mailbox", "move", "nope", "--top-level"]),
    Run(&["mailbox", "move", "Inbox/Project X", "--to", "nope"]),
    Run(&["mailbox", "move", "Inbox/Project X", "--to", "Archive", "--confirm"]),
    Run(&["email", "inbox", "Mail"]),
    Run(&["mailbox", "move", "Archive/Project X/New", "--top-level", "--confirm"]),
    Run(&["mailbox", "move", "New", "--to", "Archive/Project X"]),
    Run(&["mailbox", "mkdir", "Archive/New"]),
    Run(&["mailbox", "move", "New", "--to", "Archive"]),
    Run(&["mailbox", "rename", "Archive/Project X", "Project Y"]),
    Run(&["mailbox", "rename", "Archive/Project X", " Project Y ", "--confirm"]),
    Run(&["email", "inbox", "Mail"]),
    Run(&["mailbox", "rename", "Inbox", "x"]),
    Run(&["mailbox", "rename", "Διαγραμμένα/Old", "x"]),
    Run(&["mailbox", "rename", "Archive/Project Y", "a/b"]),
    Run(&["mailbox", "rename", "Archive/Project Y", " "]),
    Run(&["mailbox", "rename", "Archive/Project Y", "Project Y"]),
    Run(&["mailbox", "rename", "Archive/Project Y", "πρόταση"]),
    Run(&["mailbox", "rename", "nope", "x"]),
    Run(&["email", "folders"]),
    Run(&["email", "gather", "Mail"]),
    // A title as a macOS app gives it (decomposed), and the forms of an option.
    Run(&["node", "add", "/", "e\u{301}clair2", "--kind", "topic", "--tag=x"]),
    Run(&["node", "show", "e\u{301}clair2"]),
    Run(&["tree", "--", "--x"]),
    Run(&["note", "add", "2 things", "--", "-dash"]),
    Run(&["note", "show", "2 things"]),
    // Word, Excel and PowerPoint files made from text: the answers but for the size of the ZIP, then the files
    // part by part.
    Run(&["node", "add", "/", "Docs", "--kind", "topic"]),
    Write("{out}/report.md", "# Offer & terms\n\nA paragraph with **bold**, *italic*, `code` and [a link](https://example.com/a?b=1&c=2)\nover two lines.\n\n## Points\n\n- one\n- two\n  - nested\n\n1. first\n2. second\n\n> a quote\n\n| Unit | Cost |\n|:--|--:|\n| A | 10 |\n| Β | 2,5 |\n\n```\ncode block\n```\n\n\\newpage\n\n```diagram\n{\"nodes\":[{\"id\":\"a\",\"text\":\"Ask\"},{\"id\":\"b\",\"text\":\"Check\",\"shape\":\"diamond\",\"color\":\"yellow\"},{\"id\":\"c\",\"text\":\"Done\",\"color\":\"green\"}],\"edges\":[{\"from\":\"a\",\"to\":\"b\"},{\"from\":\"b\",\"to\":\"c\",\"label\":\"yes\"},{\"from\":\"c\",\"to\":\"a\",\"style\":\"dashed\"}]}\n```\n\nΤέλος.\n"),
    Loose(&["doc", "make", "Docs", "Report.docx", "{out}/report.md"]),
    Office("{root}/Docs/_documents/Report.docx"),
    Run(&["doc", "make", "Docs", "Report.docx", "{out}/report.md"]),
    Loose(&["doc", "make", "Docs", "report.DOCX", "{out}/report.md", "--overwrite"]),
    LooseWith(&["doc", "make", "Docs", "Book.xlsx", "-"], "{\"sheets\":[{\"name\":\"Costs\",\"header\":true,\"rows\":[[\"Unit\",\"Cost\",\"Day\",\"Sum\"],[\"Α\",12.5,\"2026-11-02\",\"=B2*2\"],[\"B\",1e21,\"2026-13-45\",true],[\"multi\\nline\",0.1,null,\"\"]]},{\"name\":\"Empty\",\"rows\":[],\"widths\":[5,12.5]}]}"),
    Office("{root}/Docs/_documents/Book.xlsx"),
    Run(&["doc", "folder", "add", "Docs", "Decks"]),
    Write("{out}/deck.json", "{\"slides\":[{\"layout\":\"title\",\"title\":\"The **deck**\",\"subtitle\":\"Line one\\nLine two\"},{\"title\":\"Bullets\",\"bullets\":[\"plain\",\"  - nested *italic*\",\"\\t\\t• deep `code`\"],\"notes\":\"Speaker notes\\nsecond line\"},{\"title\":\"Flow\",\"bullets\":[\"left\"],\"diagram\":{\"direction\":\"down\",\"lanes\":[\"Customer\",\"Bank\"],\"nodes\":[{\"id\":\"1\",\"text\":\"Asks\",\"lane\":\"Customer\"},{\"id\":\"2\",\"text\":\"Reads\",\"lane\":\"Bank\",\"shape\":\"box\"},{\"id\":\"3\",\"text\":\"Gets it\",\"lane\":\"Customer\",\"color\":\"light\"}],\"edges\":[{\"from\":\"1\",\"to\":\"2\"},{\"from\":\"2\",\"to\":\"3\"},{\"from\":\"1\",\"to\":\"3\",\"label\":\"at once\"}]}}]}"),
    Loose(&["doc", "make", "Docs", "Deck.pptx", "{out}/deck.json", "--folder", "Decks"]),
    Office("{root}/Docs/_documents/Decks/Deck.pptx"),
    Run(&["doc", "make", "Docs", "notes.txt", "{out}/report.md"]),
    Run(&["doc", "make", "Docs", "x.docx", "{out}/nothing.md"]),
    RunWith(&["doc", "make", "Docs", "x.docx", "-"], "  \n"),
    RunWith(&["doc", "make", "Docs", "x.xlsx", "-"], "{\"sheets\":[]}"),
    RunWith(&["doc", "make", "Docs", "x.xlsx", "-"], "{\"sheets\":[{\"name\":\"a/b\",\"rows\":[]}]}"),
    RunWith(&["doc", "make", "Docs", "x.pptx", "-"], "{\"slides\":[{\"title\":\"a\",\"diagram\":{\"nodes\":[{\"id\":\"a\"},{\"id\":\"a\"}]}}]}"),
    RunWith(&["doc", "make", "Docs", "x.docx", "-"], "```diagram\n{\"nodes\":[]}\n```\n"),
    RunWith(&["doc", "make", "nowhere", "x.docx", "-"], "text"),
    RunWith(&["doc", "make", "Docs", "x.docx", "-", "--folder", "Nope"], "text"),
    RunWith(&["doc", "make", "Docs", ".x.docx", "-"], "text"),
    Run(&["doc", "make", "Docs", "x.docx"]),
    RunWith(&["doc", "write", "Docs", "x.docx", "-"], "text"),
    // Pictures in them: a PNG of the node by its path and by its name as a document, an SVG drawn by Quick Look.
    Bytes("{root}/Docs/pic.png", fixtures::png),
    Bytes("{root}/Docs/not.png", fixtures::not_a_zip),
    Write("{root}/Docs/flow.svg", "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 400 200\"><rect x=\"10\" y=\"10\" width=\"180\" height=\"80\" fill=\"#2F5496\"/><circle cx=\"300\" cy=\"100\" r=\"60\" fill=\"#ED7D31\"/></svg>\n"),
    Write("{root}/Docs/nosize.svg", "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"100%\"></svg>\n"),
    Write("{out}/outside.png", "x"),
    LooseWith(&["doc", "make", "Docs", "Pictures.docx", "-"], "# Pictures\n\n![a picture](pic.png)\n\n![again](pic.png)\n\n![the flow](flow.svg)\n"),
    Office("{root}/Docs/_documents/Pictures.docx"),
    LooseWith(&["doc", "make", "Docs", "Pictures.pptx", "-"], "{\"slides\":[{\"title\":\"A picture\",\"image\":\"pic.png\"},{\"title\":\"A drawing\",\"image\":\"flow.svg\",\"bullets\":[\"beside it\"]}]}"),
    Office("{root}/Docs/_documents/Pictures.pptx"),
    RunWith(&["doc", "make", "Docs", "x.docx", "-"], "![x](nope.png)\n"),
    RunWith(&["doc", "make", "Docs", "x.docx", "-"], "![x](../Zeta/a.png)\n"),
    RunWith(&["doc", "make", "Docs", "x.docx", "-"], "![x]({out}/outside.png)\n"),
    RunWith(&["doc", "make", "Docs", "x.docx", "-"], "![x](not.png)\n"),
    RunWith(&["doc", "make", "Docs", "x.docx", "-"], "![x](nosize.svg)\n"),
    RunWith(&["doc", "make", "Docs", "x.docx", "-"], "![x](Report.docx)\n"),
    // Empty ones, for the user to fill in.
    Loose(&["doc", "new", "Docs", "Empty.docx"]),
    Loose(&["doc", "new", "Docs", "Empty.xlsx", "--folder", "Decks"]),
    Loose(&["doc", "new", "Docs", " Empty.pptx "]),
    Loose(&["doc", "new", "Docs", "Empty.pptx"]),
    Office("{root}/Docs/_documents/Empty.docx"),
    Office("{root}/Docs/_documents/Decks/Empty.xlsx"),
    Office("{root}/Docs/_documents/Empty.pptx"),
    Run(&["doc", "new", "Docs", "empty.DOCX"]),
    Run(&["doc", "new", "Docs", "Report.docx", "--folder", "Decks"]),
    Run(&["doc", "new", "Docs", "x.txt"]),
    Run(&["doc", "new", "Docs", "a/b.docx"]),
    Run(&["doc", "new", "Docs", "y.docx", "--folder", "Nope"]),
    Run(&["doc", "new", "Docs"]),
    Loose(&["doc", "list", "Docs"]),
    Run(&["file", "show", "Docs", "_documents/Report.docx"]),
    Run(&["file", "show", "Docs", "_documents/Book.xlsx"]),
    Run(&["file", "show", "Docs", "_documents/Decks/Deck.pptx"]),
    // A PDF of a Word or PowerPoint file, by a stand-in for LibreOffice that gives the same sample PDF.
    Bytes("{mail}/sample.pdf", fixtures::pdf_slides),
    NoSoffice(&["file", "render", "{root}/Docs/_documents/Report.docx"]),
    Run(&["file", "render", "{root}/Docs/_documents/Report.docx"]),
    Run(&["file", "render", "{root}/Docs/_documents/Report.docx"]),
    Run(&["file", "render", "{root}/Docs/_documents/Decks/Deck.pptx"]),
    Run(&["file", "render", "{root}/Docs/flow.svg"]),
    Run(&["file", "render", "{root}/Docs/missing.docx"]),
    Write("{out}/outside.docx", "x"),
    Run(&["file", "render", "{out}/outside.docx"]),
    Write("{root}/Docs/fail.docx", "x"),
    Write("{root}/Docs/nopdf.odt", "x"),
    Run(&["file", "render", "{root}/Docs/fail.docx"]),
    Run(&["file", "render", "{root}/Docs/nopdf.odt"]),
    Run(&["file", "render"]),
    // Pictures of pages: of a PDF, and of a PowerPoint file through the stand-in.
    Bytes("{root}/Docs/v1.pdf", fixtures::pdf_v1),
    Bytes("{root}/Docs/broken.pdf", fixtures::not_a_pdf),
    Run(&["file", "pictures", "Docs", "v1.pdf", "--pages", "2"]),
    Run(&["file", "pictures", "Docs", "v1.pdf"]),
    Run(&["file", "pictures", "Docs", "v1.pdf", "--pages", "4, 1-2,2"]),
    Run(&["file", "pictures", "Docs", "v1.pdf", "--pages", "3-9"]),
    Run(&["file", "pictures", "Docs", "v1.pdf", "--pages", "0"]),
    Run(&["file", "pictures", "Docs", "v1.pdf", "--pages", "2-1"]),
    Run(&["file", "pictures", "Docs", "v1.pdf", "--pages", "1-600"]),
    Run(&["file", "pictures", "Docs", "v1.pdf", "--pages", "a"]),
    Run(&["file", "pictures", "Docs", "v1.pdf", "--save", "--work", "t"]),
    Run(&["file", "pictures", "Docs", "v1.pdf", "--pages", "1,3", "--save"]),
    SameBytes("{root}/Docs/_documents/v1 - page 01.png"),
    SameBytes("{root}/Docs/_documents/v1 - page 03.png"),
    Run(&["file", "pictures", "Docs", "v1.pdf", "--pages", "2-3", "--save"]),
    Run(&["file", "pictures", "Docs", "v1.pdf", "--pages", "2-3", "--save", "--overwrite"]),
    Run(&["file", "pictures", "Docs", "v1.pdf", "--pages", "1", "--work", "look"]),
    Run(&["file", "pictures", "Docs", "v1.pdf", "--pages", "1-2", "--work", "look"]),
    Run(&["file", "pictures", "Docs", "v1.pdf", "--pages", "1-2", "--work", "look", "--overwrite"]),
    Run(&["file", "pictures", "Docs", "_documents/Decks/Deck.pptx"]),
    Run(&["file", "pictures", "Docs", "_documents/Decks/Deck.pptx", "--pages", "3", "--save"]),
    NoSoffice(&["file", "pictures", "Docs", "_documents/Pictures.pptx"]),
    NoSoffice(&["file", "pictures", "Docs", "v1.pdf", "--pages", "1"]),
    Run(&["file", "pictures", "Docs", "broken.pdf"]),
    Run(&["file", "pictures", "Docs", "fail.docx"]),
    Run(&["file", "pictures", "Docs", "pic.png"]),
    Run(&["file", "pictures", "Docs", "_documents"]),
    Run(&["file", "pictures", "Docs", "nothing.pdf"]),
    Run(&["file", "pictures", "Docs", "../Zeta/x.pdf"]),
    Run(&["file", "pictures", "Docs"]),
    Loose(&["doc", "list", "Docs"]),
    Run(&["work", "list", "Docs"]),
    // What changed between two versions: text files by sections and by paragraphs.
    RunWith(&["doc", "write", "Docs", "plan-1.md", "-"], "# Plan\n\nThe first plan of the work, with three parts.\n\n## Scope\n\nEverything in the first phase, nothing of the second.\n\n## Cost\n\nThe cost is 100 and rises by +5% a year.\n\n## Old part\n\nThis part is taken out later.\n"),
    RunWith(&["doc", "write", "Docs", "plan-2.md", "-"], "# Plan\n\nThe first plan of the work, with three parts.\n\n## Scope\n\nEverything in the first phase and a part of the second, as agreed in the meeting.\n\n## Cost\n\nThe cost is 100 and rises by -5% a year.\n\n## New part\n\nA part that was not there, about people and places.\n\n## 2026\n\n...\n"),
    RunWith(&["doc", "write", "Docs", "plan-3.txt", "-"], "One paragraph that stays.\n\nA paragraph that will change a little here.\n\nGone later.\n"),
    RunWith(&["doc", "write", "Docs", "plan-4.txt", "-"], "A paragraph that will change a bit more here.\n\nOne paragraph that stays.\n\n   \n\nBrand new words.\n"),
    RunWith(&["doc", "write", "Docs", "signs.txt", "-"], "... --- ...\n"),
    Run(&["doc", "version", "changes", "Docs", "plan-2.md"]),
    Run(&["doc", "version", "changes", "Docs", "plan-2.md", "--against", "plan-2.md"]),
    Run(&["doc", "version", "changes", "Docs", "plan-2.md", "--against", "plan-1.md"]),
    Run(&["doc", "version", "link", "Docs", "plan-1.md", "plan-2.md", "plan-3.txt", "plan-4.txt"]),
    Run(&["doc", "version", "changes", "Docs", "plan-1.md"]),
    Run(&["doc", "version", "changes", "Docs", "plan-2.md"]),
    Run(&["doc", "version", "changes", "Docs", "plan-2.md", "--pages", "1-5", "--removed", "1-9"]),
    Run(&["doc", "version", "changes", "Docs", "plan-2.md", "--pair", "4:4", "--pictures"]),
    Run(&["doc", "version", "changes", "Docs", "plan-2.md", "--pair", " 2:3 "]),
    Run(&["doc", "version", "changes", "Docs", "plan-2.md", "--pair", "9:1"]),
    Run(&["doc", "version", "changes", "Docs", "plan-2.md", "--pair", "1:9"]),
    Run(&["doc", "version", "changes", "Docs", "plan-2.md", "--pair", "1-2"]),
    Run(&["doc", "version", "changes", "Docs", "plan-2.md", "--pair", "a:1"]),
    Run(&["doc", "version", "changes", "Docs", "plan-2.md", "--pages", "x"]),
    Run(&["doc", "version", "changes", "Docs", "plan-2.md", "--removed", "0"]),
    Run(&["doc", "version", "changes", "Docs", "plan-3.txt", "--pages", "1-9"]),
    Run(&["doc", "version", "changes", "Docs", "plan-4.txt", "--pages", "1-9", "--removed", "1-9"]),
    Run(&["doc", "version", "changes", "Docs", "plan-4.txt", "--against", "signs.txt"]),
    Run(&["doc", "version", "changes", "Docs", "signs.txt", "--against", "plan-4.txt"]),
    Run(&["doc", "version", "changes", "Docs", "pic.png", "--against", "plan-4.txt"]),
    Run(&["doc", "version", "changes", "Docs", "plan-4.txt", "--against", "{root}/Docs/_documents/plan-1.md", "--pages", "1"]),
    Run(&["doc", "version", "changes", "Docs", "nothing", "--against", "plan-1.md"]),
    Run(&["doc", "version", "changes", "Docs", "plan"]),
    Run(&["doc", "version", "changes", "Docs"]),
    // Word files (by their paragraphs), workbooks (by their sheets), presentations (by their slides).
    LooseWith(&["doc", "make", "Docs", "Offer-1.docx", "-"], "# Offer\n\nThe offer is for one year and for two hundred users of the service.\n\n| Unit | Cost |\n|--|--|\n| A | 10 |\n| B | 20 |\n\nA closing paragraph that stays as it is in both versions of the offer.\n"),
    LooseWith(&["doc", "make", "Docs", "Offer-2.docx", "-"], "# Offer\n\nThe offer is for two years and for three hundred users of the service.\n\n| Unit | Cost |\n|--|--|\n| A | 10 |\n| B | 25 |\n\nA closing paragraph that stays as it is in both versions of the offer.\n\nOne more paragraph, about what comes after the first year of work.\n"),
    Run(&["doc", "version", "changes", "Docs", "Offer-2.docx", "--against", "Offer-1.docx", "--pages", "1-9", "--removed", "1-9"]),
    Run(&["doc", "version", "changes", "Docs", "Offer-2.docx", "--against", "plan-1.md"]),
    Run(&["doc", "version", "changes", "Docs", "Empty.docx", "--against", "Offer-1.docx"]),
    LooseWith(&["doc", "make", "Docs", "Book-2.xlsx", "-"], "{\"sheets\":[{\"name\":\"Costs\",\"header\":true,\"rows\":[[\"Unit\",\"Cost\",\"Day\",\"Sum\"],[\"Α\",14,\"2026-11-02\",\"=B2*2\"],[\"B\",3,\"2026-12-01\",true],[\"a row of many words so that the sheets have text enough to be compared with each other\",0.1,null,\"\"]]},{\"name\":\"People\",\"rows\":[[\"Name\",\"Unit\"],[\"Anna\",\"A\"],[\"Nikos\",\"B\"],[\"and more names follow here to make the text of this sheet long enough\",\"C\"]]}]}"),
    LooseWith(&["doc", "make", "Docs", "Book-1.xlsx", "-"], "{\"sheets\":[{\"name\":\"Costs\",\"header\":true,\"rows\":[[\"Unit\",\"Cost\",\"Day\",\"Sum\"],[\"Α\",12.5,\"2026-11-02\",\"=B2*2\"],[\"B\",3,\"2026-12-01\",true],[\"a row of many words so that the sheets have text enough to be compared with each other\",0.1,null,\"\"]]},{\"name\":\"Old\",\"rows\":[[\"this sheet is not in the later workbook and holds some words of its own for the count\"]]}]}"),
    Run(&["doc", "version", "changes", "Docs", "Book-2.xlsx", "--against", "Book-1.xlsx", "--pages", "1-2", "--removed", "1-2", "--pictures"]),
    Run(&["doc", "version", "changes", "Docs", "Book.xlsx", "--against", "Book-1.xlsx"]),
    Bytes("{root}/Docs/slides.pptx", fixtures::pptx),
    Run(&["file", "mark", "Docs", "slides.pptx", "--as", "document"]),
    Run(&["doc", "version", "changes", "Docs", "Deck.pptx", "--against", "slides.pptx", "--pages", "1-3"]),
    Run(&["doc", "version", "changes", "Docs", "slides.pptx", "--against", "Deck.pptx", "--pages", "1", "--pictures"]),
    // PDFs: the text of their pages (PDFKit's), pages matched whatever their number, pictures of the pages asked.
    Bytes("{out}/v2.pdf", fixtures::pdf_v2),
    Bytes("{out}/blank.pdf", fixtures::pdf_blank),
    Run(&["file", "mark", "Docs", "v1.pdf", "--as", "document"]),
    Run(&["file", "mark", "Docs", "broken.pdf", "--as", "document"]),
    Quiet(&["doc", "add", "Docs", "{out}/v2.pdf", "{out}/blank.pdf"]),
    Run(&["doc", "version", "link", "Docs", "v1.pdf", "v2.pdf"]),
    Run(&["doc", "version", "changes", "Docs", "v2.pdf"]),
    Run(&["doc", "version", "changes", "Docs", "v2.pdf", "--pages", "1-4", "--removed", "1-4"]),
    Run(&["doc", "version", "changes", "Docs", "v2.pdf", "--pages", "2-3", "--removed", "4", "--pictures"]),
    Run(&["doc", "version", "changes", "Docs", "v2.pdf", "--pair", "2:4", "--pictures"]),
    Run(&["doc", "version", "changes", "Docs", "v2.pdf", "--pair", "5:1"]),
    Run(&["doc", "version", "changes", "Docs", "v1.pdf", "--against", "v2.pdf", "--pages", "1"]),
    Run(&["doc", "version", "changes", "Docs", "blank.pdf", "--against", "v1.pdf", "--pages", "1-3", "--pictures"]),
    Run(&["doc", "version", "changes", "Docs", "v1.pdf", "--against", "blank.pdf", "--pages", "4", "--pair", "1:1"]),
    Run(&["doc", "version", "changes", "Docs", "blank.pdf", "--against", "plan-1.md"]),
    Run(&["doc", "version", "changes", "Docs", "broken.pdf", "--against", "v1.pdf"]),
    Run(&["doc", "version", "changes", "Docs", "v2.pdf", "--against", "plan-1.md", "--pages", "1"]),
    Run(&["doc", "version", "changes", "Docs", "v2.pdf", "--against", "Deck.pptx", "--pages", "1", "--pictures"]),
    NoSoffice(&["doc", "version", "changes", "Docs", "Deck.pptx", "--against", "v2.pdf", "--pages", "1", "--pictures"]),
    NoSoffice(&["doc", "version", "changes", "Docs", "Deck.pptx", "--against", "v2.pdf", "--pages", "1"]),
    Bytes("{root}/Docs/greek.pdf", fixtures::pdf_greek),
    Bytes("{root}/Docs/greek2.pdf", fixtures::pdf_greek2),
    Run(&["file", "mark", "Docs", "greek.pdf", "greek2.pdf", "--as", "document"]),
    Run(&["doc", "version", "changes", "Docs", "greek2.pdf", "--against", "greek.pdf", "--pages", "1-3", "--removed", "1-2"]),
    Run(&["doc", "version", "changes", "Docs", "greek.pdf", "--against", "greek2.pdf", "--pages", "1-2", "--removed", "1-3", "--pictures"]),
    Run(&["doc", "version", "changes", "Docs", "greek.pdf", "--against", "v1.pdf", "--pages", "1-2", "--removed", "1"]),
    Run(&["doc", "version", "changes", "Docs", "v1.pdf", "--against", "greek.pdf", "--pair", "1:2"]),
    Run(&["file", "pictures", "Docs", "greek.pdf", "--save"]),
    SameBytes("{root}/Docs/_documents/greek - page 01.png"),
    SameBytes("{root}/Docs/_documents/greek - page 02.png"),
    Run(&["file", "pictures", "Docs", "greek2.pdf", "--pages", "2", "--save"]),
    SameBytes("{root}/Docs/_documents/greek2 - page 02.png"),
    Run(&["file", "pictures", "Docs", "_documents/Decks/Deck.pptx", "--pages", "1-2", "--save"]),
    SameBytes("{root}/Docs/_documents/Deck - slide 01.png"),
    SameBytes("{root}/Docs/_documents/v1 - page 02.png"),
    Run(&["doc", "version", "list", "Docs"]),
    // Phase 5. Workstreams: the versions of a node's documents and attachments, with ids made of their text.
    // The files are the same bytes in both programs (a file without text gets its id from its size).
    Run(&["node", "add", "/", "Flow", "--kind", "project"]),
    Mkdir("{out}/flow"),
    Bytes("{out}/flow/Report v1.pdf", fixtures::pdf_v1),
    Bytes("{out}/flow/Report v2.pdf", fixtures::pdf_v2),
    Bytes("{out}/flow/Σημείωμα.pdf", fixtures::pdf_greek),
    Bytes("{out}/flow/Σημείωμα v2.pdf", fixtures::pdf_greek2),
    Bytes("{out}/flow/blank.pdf", fixtures::pdf_blank),
    Bytes("{out}/flow/broken.pdf", fixtures::not_a_pdf),
    Bytes("{out}/flow/slides.pptx", fixtures::pptx),
    Quiet(&["doc", "add", "Flow", "{out}/flow/Report v1.pdf", "{out}/flow/Report v2.pdf", "{out}/flow/Σημείωμα.pdf", "{out}/flow/Σημείωμα v2.pdf", "{out}/flow/blank.pdf", "{out}/flow/broken.pdf", "{out}/flow/slides.pptx"]),
    // When a document was first seen is the time of its file: the same in both, a day apart.
    Touch("{root}/Flow/_documents/Report v1.pdf", 1790000000),
    Touch("{root}/Flow/_documents/Report v2.pdf", 1790086400),
    Touch("{root}/Flow/_documents/Σημείωμα.pdf", 1790172800),
    Touch("{root}/Flow/_documents/Σημείωμα v2.pdf", 1790259200),
    Touch("{root}/Flow/_documents/blank.pdf", 1790345600),
    Touch("{root}/Flow/_documents/broken.pdf", 1790432000),
    Touch("{root}/Flow/_documents/slides.pptx", 1790518400),
    Run(&["workstream", "detect", "Flow"]),
    Run(&["workstream", "detect", "Mail"]),
    Run(&["workstream", "detect", "nowhere"]),
    Page(&["workstream", "page", "Flow"]),
    Page(&["workstream", "page", "Mail"]),
    Run(&["workstream", "pages", "Flow", "nothing"]),
    Run(&["workstream", "pictures", "Flow", "nothing", "--pages", "1"]),
    Run(&["workstream", "hide", "Flow", "nothing"]),
    RunWith(&["workstream", "save", "Flow", "-"], "not json"),
    RunWith(&["workstream", "save", "Flow", "-"], "{\"streams\":[{\"id\":\"x\",\"name\":\"x\",\"versions\":[\"nothing\"]}]}"),
    Run(&["workstream", "save", "Flow", "{out}/nothing.json"]),
    Run(&["workstream", "pages", "Flow", "77307f34"]),
    Run(&["workstream", "pages", "Flow", "77307f34d600", "--pages", "2-3,9"]),
    Run(&["workstream", "pages", "Flow", "a36a1ecbc299"]),
    Run(&["workstream", "pages", "Flow", "5363fe50e155"]),
    Run(&["workstream", "pages", "Flow", "7"]),
    Run(&["workstream", "pictures", "Flow", "77307f34d600"]),
    Run(&["workstream", "pictures", "Flow", "77307f34d600", "--pages", "1,3,9"]),
    Run(&["workstream", "pictures", "Flow", "f1fc87217023", "--pages", "2"]),
    NoSoffice(&["workstream", "pictures", "Flow", "f1fc87217023", "--pages", "1"]),
    RunWith(&["workstream", "save", "Flow", "-"], "{\"streams\":[{\"id\":\"report\",\"name\":\"The report\",\"about\":\"From the first report to the second.\",\"status\":\"done\",\"versions\":[\"1e2803b407fd\"]}],\"versions\":{\"77307f34d600\":{\"status\":\"sent\",\"change\":\"A page on staffing was added.\"}}}"),
    RunWith(&["workstream", "save", "Flow", "-"], "{\"streams\":[{\"id\":\"report\",\"name\":\"The report\",\"about\":\"From the first report to the second.\",\"status\":\"active\",\"versions\":[\"1e2803b407fd\"]}],\"versions\":{\"77307f34d600\":{\"status\":\"sent\",\"change\":\"A page on staffing was added.\"}}}"),
    RunWith(&["workstream", "save", "Flow", "-"], "{\"streams\":[{\"id\":\"report\",\"name\":\"The report\",\"about\":\"From the first report to the second.\",\"status\":\"active\",\"versions\":[\"1e2803b407fd\"]}],\"versions\":{\"77307f34d600\":{\"status\":\"sent\",\"change\":\"A page on staffing was added.\"}}}"),
    Run(&["workstream", "detect", "Flow"]),
    Run(&["workstream", "hide", "Flow", "report", "a36a1ecbc299"]),
    Run(&["workstream", "hide", "Flow", "report"]),
    Run(&["workstream", "unhide", "Flow", "report", "nothing"]),
    Run(&["workstream", "unhide", "Flow", "report"]),
    Page(&["workstream", "page", "Flow"]),
    Run(&["node", "show", "Flow"]),
    Run(&["workstream", "clear", "Flow"]),
    Run(&["workstream", "detect", "Flow"]),
    // The story of a node: chapters with checked references, in two languages, as a page and as a file to carry.
    Run(&["story", "sources", "Flow", "--text"]),
    Run(&["story", "sources", "Mail", "--text"]),
    Run(&["story", "sources", "Mail", "--from", "2026-13-01"]),
    Run(&["story", "sources", "Mail", "--from", "2026-11-03", "--to", "2026-11-30"]),
    Run(&["story", "show", "Mail"]),
    Run(&["story", "show", "Mail", "--language", "fr"]),
    Page(&["story", "page", "Mail"]),
    Run(&["story", "export", "Mail", "--to", "{out}/story.html"]),
    RunWith(&["story", "save", "Mail", "-"], "{}"),
    RunWith(&["story", "save", "Mail", "-"], "not json"),
    RunWith(&["story", "save", "Mail", "-"], "{\"chapter\":{\"id\":\"x\",\"title\":\"x\",\"from\":\"2026-11-02\",\"to\":\"2026-11-02\",\"text\":\"[[email:nothing00|an email]] and [[file:478e6fdafe/none.pdf]].\"}}"),
    RunWith(&["story", "save", "Mail", "-"], "{\"title\":\"Mail <b>so far</b>\",\"summary\":\"From the offer to the <i>answer</i>.\",\"chapter\":{\"id\":\"offer\",\"title\":\"The offer\",\"from\":\"2026-11-02\",\"to\":\"2026-11-02\",\"text\":\"The supplier sent [[email:478e6fdafe|the first offer]] with [[file:478e6fdafe/offer.pdf|its PDF]].\\n\\n<script>window.bad=1</script> See [the site](http://example.com/x) and ![a picture](http://example.com/p.png).\\n\\n- **Agreed** on the *scope*\\n- then [[version:371923b3db19]]\\n\\n## Next\\n> quoted\"}}"),
    RunWith(&["story", "save", "Mail", "-"], "{\"chapter\":{\"id\":\"answer\",\"title\":\"The answer\",\"from\":\"2026-11-03\",\"to\":\"2026-11-04\",\"text\":\"Nothing is cited here.\"}}"),
    Run(&["story", "show", "Mail"]),
    Page(&["story", "page", "Mail"]),
    RunWith(&["story", "save", "Mail", "-"], "{\"language\":\"el\",\"chapter\":{\"id\":\"offer\",\"title\":\"Η προσφορά\",\"text\":\"Ο προμηθευτής έστειλε [[email:478e6fdafe|την πρώτη προσφορά]].\"}}"),
    Run(&["story", "show", "Mail", "--language", "el"]),
    Page(&["story", "page", "Mail"]),
    Run(&["story", "sources", "Mail"]),
    Run(&["story", "export", "Mail", "--to", "{out}/story.txt"]),
    Run(&["story", "export", "Mail"]),
    Run(&["story", "export", "Mail", "--to", "{out}/none/story.html"]),
    Run(&["story", "export", "Mail", "--to", "{out}/story.html", "--language", "el"]),
    Run(&["story", "export", "Mail", "--to", "{out}/story.html"]),
    Run(&["story", "export", "Mail", "--to", "{out}/story.html", "--overwrite"]),
    Run(&["check"]),
    Run(&["story", "clear", "Mail"]),
    Run(&["story", "clear", "Mail"]),
    Run(&["story", "show", "Mail"]),
    Run(&["search", "προσφορά", "--in", "Mail"]),
    Run(&["prompt", "list", "Mail"]),
    Run(&["skill", "list"]),
    Run(&["skill", "show", "nothing"]),
    // A document through the story: links to versions of one document, with the arrows between them.
    RunWith(&["story", "save", "Flow", "-"], "{\"chapter\":{\"id\":\"report\",\"title\":\"The report\",\"from\":\"2026-01-01\",\"to\":\"2026-12-31\",\"text\":\"It began with [[version:1e2803b407fd|the first report]] and went on to [[version:77307f34d600]].\\n\\n- again [[version:1e2803b407fd]] and **[[version:77307f34d600|the second]]**\\n- the note [[version:a36a1ecbc299]], later [[version:67a6c54ea7c1]], and [[doc:slides.pptx]]\\n\\nLast, [[doc:Report v2.pdf|the document itself]].\"}}"),
    Run(&["story", "show", "Flow"]),
    Page(&["story", "page", "Flow"]),
    Run(&["story", "export", "Flow", "--to", "{out}/flow.html"]),
    // Settings, prompts, skills, Claude Code in a terminal (said, never opened).
    Run(&["config", "set", "{P}CLAUDE_COMMAND", "claude-max"]),
    Run(&["config", "set", "{P}CLAUDE_TERMINAL", "ghostty"]),
    Run(&["config", "set", "{P}GHOSTTY_APP", "{out}"]),
    Run(&["config", "set", "NOT_A_SETTING", "x"]),
    Run(&["config", "set", "{P}CLAUDE_MODEL"]),
    RunWith(&["config", "set", "{P}CLAUDE_MODEL", "-"], "claude-opus-5-5\n"),
    Run(&["node", "claude", "Flow", "--dry-run"]),
    Run(&["node", "claude", "nowhere", "--dry-run"]),
    Run(&["config", "set", "{P}CLAUDE_MODEL", "x; rm -rf ~"]),
    Run(&["node", "claude", "Flow", "--dry-run"]),
    Run(&["config", "unset", "{P}CLAUDE_MODEL"]),
    Run(&["config", "unset", "{P}GHOSTTY_APP"]),
    Run(&["node", "claude", "Flow", "--dry-run"]),
    Run(&["config", "set", "{P}CLAUDE_TERMINAL", "screen"]),
    Run(&["node", "claude", "Flow", "--dry-run"]),
    Run(&["config", "unset", "{P}CLAUDE_TERMINAL"]),
    Run(&["config", "unset", "{P}CLAUDE_COMMAND"]),
    Run(&["config", "unset", "{P}CLAUDE_COMMAND"]),
    Run(&["prompt", "add", "--app", "weekly", "The week", "Sum up the week of this project."]),
    Run(&["prompt", "add", "--app", "weekly", "Again", "x"]),
    Run(&["prompt", "add", "--app", "Not A Name", "x", "x"]),
    RunWith(&["prompt", "add", "Flow", "weekly", "Η εβδομάδα", "-", ], "Τι έγινε αυτή την εβδομάδα;\n"),
    Run(&["prompt", "add", "Flow", "risks", "Risks", "List the open risks.", "--show", "project"]),
    Run(&["prompt", "add", "--app", "hidden", "Hidden", "Shown nowhere.", "--show", "none"]),
    Run(&["prompt", "add", "--app", "bad", "Bad", "x", "--show", "everywhere"]),
    Run(&["prompt", "list", "--app"]),
    Run(&["prompt", "list", "Flow"]),
    Run(&["prompt", "list", "Mail"]),
    // At the application's level upstream's `prompt update` and `prompt remove` change nothing (Worktree BUG-047:
    // the prompt found is never the one of the list read again); they are compared at a node's level only.
    Run(&["prompt", "update", "Flow", "weekly", "--title", "This week", "--body", "What happened this week?", "--show", "collection"]),
    RunWith(&["prompt", "update", "Flow", "risks", "--body", "-"], "Which risks are open?\n"),
    Run(&["prompt", "update", "Flow", "risks"]),
    Run(&["prompt", "update", "--app", "nothing", "--title", "x"]),
    Run(&["prompt", "update", "Flow", "risks", "--name", "weekly"]),
    Run(&["prompt", "off", "Mail", "weekly"]),
    Run(&["prompt", "off", "Mail", "nothing"]),
    Run(&["prompt", "list", "Mail"]),
    Run(&["prompt", "on", "Mail", "weekly"]),
    Run(&["prompt", "on", "Mail", "weekly"]),
    Run(&["prompt", "remove", "Flow", "weekly"]),
    Run(&["prompt", "remove", "Flow", "weekly"]),
    Run(&["prompt", "remove", "Flow", "risks"]),
    Run(&["prompt", "list", "--app"]),
    Run(&["prompt", "list", "Flow"]),
    Run(&["node", "show", "Flow"]),
    Mkdir("{out}/skills/Diagrams"),
    Write("{out}/skills/Diagrams/SKILL.md", "---\nname: diagrams\ndescription: Draw a diagram of what was said.\n---\n\n# Diagrams\n\nRead notes.md, then draw.\n"),
    Write("{out}/skills/Diagrams/notes.md", "Boxes and arrows.\n"),
    Mkdir("{out}/skills/empty"),
    Run(&["skill", "add", "{out}/skills/empty"]),
    Run(&["skill", "add", "{out}/skills/nowhere"]),
    Run(&["skill", "add", "{out}/skills/Diagrams"]),
    Run(&["skill", "add", "{out}/skills/Diagrams"]),
    Run(&["skill", "add", "{out}/skills/Diagrams", "--name", "diagrams 2"]),
    Run(&["skill", "list"]),
    Run(&["skill", "show", "diagrams"]),
    Run(&["skill", "show", "diagrams", "notes.md"]),
    Run(&["skill", "show", "diagrams", "../x"]),
    Run(&["skill", "remove", "diagrams"]),
    Run(&["skill", "remove", "diagrams"]),
    Run(&["skill", "list"]),
    // Meetings: untype's folders, linked by reference and found again after a rename.
    Run(&["meeting", "available"]),
    Mkdir("{out}/meetings/recording-2026-11-10-10-00"),
    Write("{out}/meetings/recording-2026-11-10-10-00/recording-2026-11-10-10-00.transcript.txt", "Speaker 1: we agreed on the budget\n"),
    Write("{out}/meetings/recording-2026-11-10-10-00/recording-2026-11-10-10-00.system.transcript.jsonl", "{}\n"),
    Write("{out}/meetings/recording-2026-11-10-10-00/recording-2026-11-10-10-00.mic.m4a", ""),
    Mkdir("{out}/meetings/Credit-recording-2026-11-13-17-02-clean-2026-11-21-23-29-40"),
    Write("{out}/meetings/Credit-recording-2026-11-13-17-02-clean-2026-11-21-23-29-40/recording-2026-11-13-17-02.microphone.transcript.jsonl", "{\"source\":\"microphone\",\"timestamp\":\"2026-11-13T15:02:58Z\",\"speaker\":\"1\",\"text\":\"I will send the memo\"}\n{\"source\":\"microphone\",\"timestamp\":\"2026-11-13T15:04:10Z\",\"speaker\":\"1\",\"text\":\"by Friday\"}\n"),
    Write("{out}/meetings/Credit-recording-2026-11-13-17-02-clean-2026-11-21-23-29-40/recording-2026-11-13-17-02.system.transcript.jsonl", "{\"source\":\"system\",\"timestamp\":\"2026-11-13T15:03:20Z\",\"speaker\":\"1\",\"text\":\"the committee meets on Monday\"}\n\n"),
    Write("{out}/meetings/Credit-recording-2026-11-13-17-02-clean-2026-11-21-23-29-40/recording-2026-11-13-17-02.mic.m4a", ""),
    Mkdir("{out}/meetings/not-a-meeting"),
    Meetings,
    Run(&["meeting", "available"]),
    Run(&["meeting", "available", "--match", "credit"]),
    Run(&["meeting", "available", "--since", "2026-11-12"]),
    Run(&["meeting", "link", "Flow", "recording-2026-11-10-10-00", "--note", "kickoff"]),
    Run(&["meeting", "link", "Flow", "recording-2026-11-10-10-00"]),
    Run(&["meeting", "link", "Mail", "Credit"]),
    Run(&["meeting", "link", "Flow", "2026-11-13"]),
    Run(&["meeting", "link", "Flow", "nothing"]),
    Run(&["meeting", "available", "--unlinked"]),
    Run(&["meeting", "list", "Flow"]),
    Run(&["meeting", "list", "/", "--recursive"]),
    Run(&["meeting", "where", "Credit"]),
    Run(&["meeting", "where", "nothing"]),
    Run(&["meeting", "transcript", "Mail", "Credit"]),
    Run(&["meeting", "transcript", "Flow", "recording-2026-11-10-10-00"]),
    Run(&["meeting", "transcript", "Flow", "nothing"]),
    Run(&["meeting", "open", "Flow", "Credit"]),
    Rename("{out}/meetings/recording-2026-11-10-10-00", "{out}/meetings/Kickoff-recording-2026-11-10-10-00"),
    Run(&["meeting", "list", "Flow"]),
    Run(&["meeting", "where", "Kickoff"]),
    Run(&["node", "show", "Flow"]),
    Run(&["workstream", "detect", "Flow"]),
    Page(&["workstream", "page", "Flow"]),
    Run(&["story", "sources", "Flow"]),
    Run(&["search", "budget", "--in", "Flow", "--transcripts"]),
    Run(&["search", "committee", "--in", "Mail", "--transcripts"]),
    Run(&["search", "committee", "--in", "Mail"]),
    Run(&["check"]),
    Run(&["meeting", "unlink", "Flow", "Credit"]),
    Run(&["meeting", "unlink", "Flow", "Credit"]),
    Run(&["meeting", "list", "Flow"]),
    Run(&["trash", "list"]),
    // The web: what is refused before anything is asked of the network.
    Run(&["web", "search", "x"]),
    Run(&["web", "read", "http://127.0.0.1:9/"]),
    Run(&["web", "read", "http://[::1]/x"]),
    Run(&["web", "read", "ftp://example.com/x"]),
    Run(&["web", "read", "not an address"]),
    Run(&["commands"]),
    Run(&["help"]),
];

struct Program {
    name: &'static str,
    command: Vec<String>,
    /// The start of its settings' names.
    prefix: &'static str,
    base: PathBuf,
    ids: BTreeMap<String, String>,
    zone: &'static str,
    keep_times: bool,
    /// Whether the setting that names the mail command is given.
    mail: bool,
    /// Whether the setting that names LibreOffice is given.
    soffice: bool,
    /// Whether the sizes of files are taken out of what is compared.
    loose: bool,
    hash: String,
    /// Whether the setting that names the meetings folder is given.
    meetings: bool,
    /// What the last command wrote to its standard output, as it was.
    said: String,
}

impl Program {
    fn place(&self, text: &str) -> String {
        let text = text.replace("{root}", &self.base.join("root").to_string_lossy()).replace("{out}", &self.base.join("out").to_string_lossy());
        // `{mail}`: the folder of the stand-in mail command, which keeps its state beside itself. `{hash}`: the
        // last hash this program answered (of a draft, of an email's text).
        // `{P}`: the start of the names of the program's settings.
        text.replace("{mail}", &self.base.join("mail").to_string_lossy()).replace("{hash}", &self.hash).replace("{P}", self.prefix)
    }

    fn run(&mut self, args: &[&str], input: Option<&str>) -> String {
        let mut command = Command::new(&self.command[0]);
        command.args(&self.command[1..]).args(args.iter().map(|a| self.place(a)));
        command.env_clear().env("PATH", std::env::var("PATH").unwrap_or_default()).env("HOME", self.base.join("home")).env("TZ", self.zone).env("SHELL", "/bin/zsh");
        command.env(format!("{}ROOT", self.prefix), self.base.join("root")).current_dir(self.base.join("cwd"));
        if self.mail {
            command.env(format!("{}MAIL_COMMAND", self.prefix), self.base.join("mail").join("fake-mail.cjs"));
        }
        if self.meetings {
            command.env(format!("{}MEETINGS_DIR", self.prefix), self.base.join("out").join("meetings"));
        }
        if self.soffice {
            command.env(format!("{}SOFFICE_COMMAND", self.prefix), self.base.join("mail").join("fake-soffice.sh"));
        }
        command.stdin(std::process::Stdio::piped()).stdout(std::process::Stdio::piped()).stderr(std::process::Stdio::piped());
        let mut child = command.spawn().unwrap_or_else(|e| panic!("{} did not start: {e}", self.name));
        {
            use std::io::Write;
            let mut stdin = child.stdin.take().unwrap();
            stdin.write_all(self.place(input.unwrap_or("")).as_bytes()).unwrap();
        }
        let out = child.wait_with_output().unwrap();
        self.said = String::from_utf8_lossy(&out.stdout).into_owned();
        let text = format!("exit {}\n--- stdout\n{}--- stderr\n{}", out.status.code().unwrap_or(-1), String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
        if let Some(at) = text.find("\"hash\": \"") {
            self.hash = text[at + 9..].chars().take_while(|c| *c != '"').collect();
        }
        self.scrub(&text)
    }

    /// What may differ between the two programs is taken out: their folders, times, ids and names.
    fn scrub(&mut self, text: &str) -> String {
        let base = self.base.to_string_lossy().into_owned();
        let mut text = text.replace(&base, "<BASE>");
        if self.name == "upstream" {
            text = text.replace("WORKTREE_", "WORKTRAIL_").replace("worktree.json", "@@MARKER@@").replace("worktree", "worktrail");
            text = text.replace("Worktree.app", "WorkTrail").replace("Worktree", "WorkTrail").replace("@@MARKER@@", "worktree.json");
        }
        if self.name != "upstream" {
            // The two pages speak to the app under upstream's name in both programs (the app that shows them is one).
            text = text.replace("messageHandlers.worktree", "messageHandlers.worktrail").replace("window.worktreeReply", "window.worktrailReply");
        }
        let text = if self.keep_times { text } else { scrub_times(&text) };
        let text = scrub_versions(&text);
        let text = if self.loose { scrub_sizes(&text) } else { text };
        // An id is learned where a command first answers it, and replaced everywhere after.
        let mut rest = text.as_str();
        while let Some(at) = rest.find("\"id\": \"") {
            let after = &rest[at + 7..];
            let id: String = after.chars().take_while(|c| *c != '"').collect();
            if id.len() == 8 && !self.ids.contains_key(&id) {
                let name = format!("<id {}>", self.ids.len() + 1);
                self.ids.insert(id, name);
            }
            rest = after;
        }
        let mut text = text.clone();
        for (id, name) in &self.ids {
            text = text.replace(id, name);
        }
        text
    }
}

/// Times, as they are written in JSON (`2026-12-12T10:00:00.000Z`), in the names of the trash
/// (`2026-12-12T10-00-00-000Z`) and in the headings of notes (`2026-12-12 10:00`).
fn scrub_times(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let shape = |at: usize, pattern: &str| -> bool {
        pattern.chars().enumerate().all(|(i, p)| match (p, chars.get(at + i)) {
            ('d', Some(c)) => c.is_ascii_digit(),
            ('s', Some(c)) => *c == ':' || *c == '-' || *c == '.',
            (p, Some(c)) => p == *c,
            _ => false,
        })
    };
    let mut out = String::new();
    let mut i = 0;
    while i < chars.len() {
        if shape(i, "dddd-dd-ddTddsddsddsdddZ") {
            out.push_str("<time>");
            i += 24;
        } else if shape(i, "dddd-dd-dd dd:dd") {
            out.push_str("<minute>");
            i += 16;
        } else {
            out.push(chars[i]);
            i += 1;
        }
    }
    out
}

/// The name a file's version has in the tool's folder (20 hex digits, from its path, size and time): the two
/// programs keep theirs apart and name them their own way.
fn scrub_versions(text: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    loop {
        let found = ["/renditions/", "/page-pictures/", "/page-text/"].iter().filter_map(|m| rest.find(m).map(|at| at + m.len())).min();
        let Some(at) = found else { break };
        out.push_str(&rest[..at]);
        rest = &rest[at..];
        if rest.len() >= 20 && rest.as_bytes()[..20].iter().all(u8::is_ascii_hexdigit) {
            out.push_str("<version>");
            rest = &rest[20..];
        }
    }
    out + rest
}

fn scrub_sizes(text: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(at) = rest.find("\"size\": ") {
        out.push_str(&rest[..at + 8]);
        out.push_str("<size>");
        rest = rest[at + 8..].trim_start_matches(|c: char| c.is_ascii_digit());
    }
    out + rest
}

/// The parts of a Word, Excel or PowerPoint file, as they are compared: text but for the moment and the name of
/// the program, a PNG as its size and pixels, anything else as it is.
fn office_parts(program: &Program, path: &str) -> Vec<String> {
    let Ok(bytes) = std::fs::read(program.place(path)) else { return vec![format!("{path} is not there")] };
    let Ok(zip) = worktrail_office::zip::ZipArchive::new(bytes) else { return vec![format!("{path} is not a ZIP file")] };
    zip.names()
        .iter()
        .map(|name| {
            let data = zip.read(name).unwrap();
            if name.ends_with(".png") && data.starts_with(&[0x89, b'P', b'N', b'G']) {
                let (mut head, mut packed, mut at) = (Vec::new(), Vec::new(), 8);
                while at + 8 <= data.len() {
                    let length = u32::from_be_bytes([data[at], data[at + 1], data[at + 2], data[at + 3]]) as usize;
                    match &data[at + 4..at + 8] {
                        b"IHDR" => head = data[at + 8..at + 8 + length].to_vec(),
                        b"IDAT" => packed.extend(&data[at + 8..at + 8 + length]),
                        _ => {}
                    }
                    at += 12 + length;
                }
                let pixels = miniz_oxide::inflate::decompress_to_vec_zlib(&packed).unwrap();
                return format!("{name}: a PNG {head:?} of {} bytes of pixels, sum {}", pixels.len(), worktrail_office::zip::crc32(&pixels));
            }
            if !(name.ends_with(".xml") || name.ends_with(".rels")) {
                return format!("{name}: {} bytes, sum {}", data.len(), worktrail_office::zip::crc32(&data));
            }
            let mut text = String::from_utf8(data).unwrap();
            if program.name == "upstream" {
                text = text.replace("<dc:creator>worktree</dc:creator>", "<dc:creator>worktrail</dc:creator>").replace("name=\"Worktree", "name=\"WorkTrail");
            }
            // "…>2026-12-12T10:00:00Z<…": the moment the file was made.
            let chars: Vec<char> = text.chars().collect();
            let moment = |at: usize| "dddd-dd-ddTdd:dd:ddZ".chars().enumerate().all(|(i, p)| chars.get(at + i).is_some_and(|c| if p == 'd' { c.is_ascii_digit() } else { *c == p }));
            let (mut out, mut i) = (String::new(), 0);
            while i < chars.len() {
                if moment(i) {
                    out.push_str("<second>");
                    i += 20;
                } else {
                    out.push(chars[i]);
                    i += 1;
                }
            }
            format!("{name}: {out}")
        })
        .collect()
}

/// The trash is listed by the time each thing was removed, to the millisecond. Things removed by one command
/// can share a millisecond in the faster program and not in the other, and then their order is the folder's, not
/// a rule of either program. So for the `trash` commands the items are compared in one order: by their text.
fn in_one_order(args: &[&str], text: String) -> String {
    if args.first() != Some(&"trash") {
        return text;
    }
    let Some((head, rest)) = text.split_once("--- stdout\n") else { return text };
    let Some((out, err)) = rest.split_once("--- stderr\n") else { return text };
    let sorted = |items: &serde_json::Value| -> serde_json::Value {
        let mut items: Vec<serde_json::Value> = items.as_array().cloned().unwrap_or_default();
        items.sort_by_key(|item| item.to_string());
        serde_json::Value::Array(items)
    };
    let out = match serde_json::from_str::<serde_json::Value>(out) {
        Ok(list @ serde_json::Value::Array(_)) => format!("{:#}\n", sorted(&list)),
        Ok(serde_json::Value::Object(mut answer)) if answer.contains_key("erased") => {
            answer["erased"] = sorted(&answer["erased"]);
            format!("{:#}\n", serde_json::Value::Object(answer))
        }
        _ => out.to_string(),
    };
    // "This erases for good 3 item(s) of the trash (…): \"a\", \"b\", \"c\". It cannot be undone."
    let err = match (err.find(" bytes): "), err.find(". It cannot be undone.")) {
        (Some(from), Some(to)) if from < to => {
            let mut names: Vec<&str> = err[from + 9..to].split(", ").collect();
            names.sort();
            format!("{}{}{}", &err[..from + 9], names.join(", "), &err[to..])
        }
        _ => err.to_string(),
    };
    format!("{head}--- stdout\n{out}--- stderr\n{err}")
}

/// Every file and folder under a folder, with the content of the files the tool writes.
fn listing(program: &mut Program, dir: &Path, prefix: &str, out: &mut Vec<String>) {
    let mut entries: Vec<_> = std::fs::read_dir(dir).unwrap().map(|e| e.unwrap()).collect();
    entries.sort_by_key(|e| e.file_name());
    for entry in entries {
        let name = entry.file_name().to_string_lossy().into_owned();
        let path = format!("{prefix}/{name}");
        if entry.file_type().unwrap().is_dir() {
            out.push(program.scrub(&format!("{path}/")));
            listing(program, &entry.path(), &path, out);
        } else {
            let content = std::fs::read_to_string(entry.path()).unwrap_or_default();
            out.push(program.scrub(&format!("{path}\n{content}")));
        }
    }
}

fn fresh(name: &str) -> PathBuf {
    let base = std::env::temp_dir().join(format!("wt-parity-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    for sub in ["root", "out", "home", "cwd", "mail"] {
        std::fs::create_dir_all(base.join(sub)).unwrap();
    }
    // The stand-in mail command (upstream's own, of its tests): each program has its copy, with its own mailbox.
    let stand_in = base.join("mail").join("fake-mail.cjs");
    std::fs::copy(concat!(env!("CARGO_MANIFEST_DIR"), "/../../test_scripts/fake-mail.cjs"), &stand_in).unwrap();
    #[cfg(unix)]
    std::fs::set_permissions(&stand_in, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
    let stand_in = base.join("mail").join("fake-soffice.sh");
    std::fs::copy(concat!(env!("CARGO_MANIFEST_DIR"), "/../../test_scripts/fake-soffice.sh"), &stand_in).unwrap();
    #[cfg(unix)]
    std::fs::set_permissions(&stand_in, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
    // The root starts as a folder that is not there: `init` makes it.
    std::fs::remove_dir(base.join("root")).unwrap();
    base.canonicalize().unwrap()
}

#[test]
#[ignore = "needs WORKTRAIL_UPSTREAM_CLI (run test_scripts/parity.sh)"]
fn the_same_commands_give_the_same_answers_and_files() {
    let upstream_cli = std::env::var("WORKTRAIL_UPSTREAM_CLI").expect("WORKTRAIL_UPSTREAM_CLI names upstream's dist/src/main.js");
    let mut upstream = Program { name: "upstream", command: vec!["node".into(), upstream_cli], prefix: "WORKTREE_", base: fresh("up"), ids: BTreeMap::new(), zone: "UTC", keep_times: false, mail: true, soffice: true, loose: false, hash: String::new(), meetings: false, said: String::new() };
    let mut ours = Program { name: "worktrail", command: vec![env!("CARGO_BIN_EXE_worktrail").into()], prefix: "WORKTRAIL_", base: fresh("rs"), ids: BTreeMap::new(), zone: "UTC", keep_times: false, mail: true, soffice: true, loose: false, hash: String::new(), meetings: false, said: String::new() };
    let mut different = Vec::new();
    // What worktrail answered to every compared command, for a reader (WORKTRAIL_PARITY_TRANSCRIPT names the file).
    let mut transcript = String::new();
    let mut offices = 0;
    let mut pages = 0;
    // The arrows from a version of a document to the one before and after it, in the pages of stories.
    let mut hops = 0;
    for (number, step) in STEPS.iter().enumerate() {
        match step {
            Run(args) | RunWith(args, _) => {
                let input = if let RunWith(_, input) = step { Some(*input) } else { None };
                let (theirs, mine) = (in_one_order(args, upstream.run(args, input)), in_one_order(args, ours.run(args, input)));
                // The two do not agree by both failing: the first node is made by both.
                if number == 4 {
                    assert!(theirs.starts_with("exit 0\n") && mine.starts_with("exit 0\n"), "the first node add failed:\n{theirs}\n{mine}");
                }
                transcript.push_str(&format!("### {number}: {}\n{mine}\n", args.join(" ")));
                if theirs != mine {
                    different.push(format!("step {number}: {}\n=== upstream\n{theirs}\n=== worktrail\n{mine}", args.join(" ")));
                }
            }
            Mkdir(path) => {
                for p in [&upstream, &ours] {
                    std::fs::create_dir_all(p.place(path)).unwrap();
                }
            }
            Write(path, content) => {
                for p in [&upstream, &ours] {
                    std::fs::write(p.place(path), content).unwrap();
                }
            }
            Bytes(path, make) => {
                let bytes = make();
                for p in [&upstream, &ours] {
                    std::fs::write(p.place(path), &bytes).unwrap();
                }
            }
            Touch(path, seconds) => {
                let time = std::time::UNIX_EPOCH + std::time::Duration::from_secs(*seconds);
                for p in [&upstream, &ours] {
                    let file = std::fs::OpenOptions::new().write(true).open(p.place(path)).unwrap();
                    file.set_times(std::fs::FileTimes::new().set_accessed(time).set_modified(time)).unwrap();
                }
            }
            Zone(zone) => {
                upstream.zone = zone;
                ours.zone = zone;
            }
            Quiet(args) => {
                for p in [&mut upstream, &mut ours] {
                    let answer = p.run(args, None);
                    assert!(answer.starts_with("exit 0\n"), "step {number} of {}: {}\n{answer}", p.name, args.join(" "));
                }
            }
            Cross(from, to) => {
                let (theirs, mine) = (std::fs::read(upstream.place(from)).unwrap(), std::fs::read(ours.place(from)).unwrap());
                std::fs::write(upstream.place(to), mine).unwrap();
                std::fs::write(ours.place(to), theirs).unwrap();
            }
            Exact(args) => {
                upstream.keep_times = true;
                ours.keep_times = true;
                let (theirs, mine) = (upstream.run(args, None), ours.run(args, None));
                upstream.keep_times = false;
                ours.keep_times = false;
                if theirs != mine {
                    different.push(format!("step {number}: {}\n=== upstream\n{theirs}\n=== worktrail\n{mine}", args.join(" ")));
                }
            }
            Mtime(path, seconds) => {
                for p in [&upstream, &ours] {
                    let found = std::fs::metadata(p.place(path)).and_then(|m| m.modified()).ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_secs());
                    if found != Some(*seconds) {
                        different.push(format!("step {number}: the time of {path} in {} is {found:?}, not {seconds}", p.name));
                    }
                }
            }
            NoMail(args) => {
                upstream.mail = false;
                ours.mail = false;
                let (theirs, mine) = (upstream.run(args, None), ours.run(args, None));
                upstream.mail = true;
                ours.mail = true;
                if theirs != mine {
                    different.push(format!("step {number}: {} (no mail command)\n=== upstream\n{theirs}\n=== worktrail\n{mine}", args.join(" ")));
                }
            }
            NoSoffice(args) => {
                upstream.soffice = false;
                ours.soffice = false;
                let (theirs, mine) = (upstream.run(args, None), ours.run(args, None));
                upstream.soffice = true;
                ours.soffice = true;
                transcript.push_str(&format!("### {number} (no LibreOffice): {}\n{mine}\n", args.join(" ")));
                if theirs != mine {
                    different.push(format!("step {number}: {} (no LibreOffice)\n=== upstream\n{theirs}\n=== worktrail\n{mine}", args.join(" ")));
                }
            }
            Loose(args) | LooseWith(args, _) => {
                let input = if let LooseWith(_, input) = step { Some(*input) } else { None };
                upstream.loose = true;
                ours.loose = true;
                let (theirs, mine) = (upstream.run(args, input), ours.run(args, input));
                upstream.loose = false;
                ours.loose = false;
                transcript.push_str(&format!("### {number}: {}\n{mine}\n", args.join(" ")));
                if theirs != mine {
                    different.push(format!("step {number}: {}\n=== upstream\n{theirs}\n=== worktrail\n{mine}", args.join(" ")));
                }
            }
            Office(path) => {
                let (theirs, mine) = (office_parts(&upstream, path), office_parts(&ours, path));
                assert!(theirs.len() >= 6, "step {number}: upstream made no file at {path}: {theirs:?}");
                offices += 1;
                if theirs.len() != mine.len() {
                    different.push(format!("step {number}: {path} has {} parts upstream and {} here", theirs.len(), mine.len()));
                }
                for (t, m) in theirs.iter().zip(&mine) {
                    if t != m {
                        let at = t.chars().zip(m.chars()).position(|(a, b)| a != b).unwrap_or(0);
                        let around = |s: &str| s.chars().skip(at.saturating_sub(100)).take(240).collect::<String>();
                        different.push(format!("step {number}: a part of {path} differs at {at}\n=== upstream\n…{}\n=== worktrail\n…{}", around(t), around(m)));
                    }
                }
            }
            Page(args) => {
                let (theirs, mine) = (upstream.run(args, None), ours.run(args, None));
                transcript.push_str(&format!("### {number}: {}\n{mine}\n", args.join(" ")));
                if theirs != mine {
                    different.push(format!("step {number}: {}\n=== upstream\n{theirs}\n=== worktrail\n{mine}", args.join(" ")));
                }
                let page = |p: &mut Program| {
                    let file = serde_json::from_str::<serde_json::Value>(&p.said).ok().and_then(|v| v["file"].as_str().map(str::to_string)).unwrap_or_else(|| panic!("step {number}: {} named no page: {}", p.name, p.said));
                    let text = std::fs::read_to_string(&file).unwrap_or_else(|e| panic!("step {number}: {} wrote no page at {file}: {e}", p.name));
                    // The page speaks to the app under upstream's name in both programs: one name here, to compare.
                    p.scrub(&text).replace("worktree", "worktrail")
                };
                let (theirs, mine) = (page(&mut upstream), page(&mut ours));
                hops += mine.matches("<span class=\"hop\">").count();
                assert!(theirs.len() > 5000, "step {number}: upstream's page is {} long", theirs.len());
                pages += 1;
                if theirs != mine {
                    let at = theirs.chars().zip(mine.chars()).position(|(a, b)| a != b).unwrap_or(theirs.chars().count().min(mine.chars().count()));
                    let around = |s: &str| s.chars().skip(at.saturating_sub(200)).take(500).collect::<String>();
                    different.push(format!("step {number}: the page of {} differs at {at}\n=== upstream\n…{}\n=== worktrail\n…{}", args.join(" "), around(&theirs), around(&mine)));
                }
            }
            Meetings => {
                upstream.meetings = true;
                ours.meetings = true;
            }
            SameBytes(path) => {
                let (theirs, mine) = (std::fs::read(upstream.place(path)), std::fs::read(ours.place(path)));
                assert!(theirs.is_ok(), "step {number}: upstream made no file at {path}");
                if theirs.ok() != mine.ok() {
                    different.push(format!("step {number}: {path} holds other bytes in the two"));
                }
            }
            Rename(from, to) => {
                for p in [&upstream, &ours] {
                    std::fs::rename(p.place(from), p.place(to)).unwrap();
                }
            }
        }
    }
    if let Ok(file) = std::env::var("WORKTRAIL_PARITY_TRANSCRIPT") {
        std::fs::write(file, &transcript).unwrap();
    }
    // What each program asked of the mailbox: the same calls (in any order: upstream asks four at a time).
    let calls = |p: &Program| {
        let mut lines: Vec<String> = std::fs::read_to_string(p.base.join("mail").join("calls.log")).unwrap_or_default().lines().map(str::to_string).collect();
        lines.sort();
        lines
    };
    let (theirs, mine) = (calls(&upstream), calls(&ours));
    assert!(theirs.len() > 50, "the stand-in mail command was not called: {} calls", theirs.len());
    if theirs != mine {
        let only = |a: &[String], b: &[String]| a.iter().filter(|line| !b.contains(line)).cloned().collect::<Vec<_>>().join("\n");
        different.push(format!("the mailbox was asked {} things by upstream and {} by worktrail\n=== only upstream\n{}\n=== only worktrail\n{}", theirs.len(), mine.len(), only(&theirs, &mine), only(&mine, &theirs)));
    }
    assert!(hops >= 4, "only {hops} links to versions with arrows were compared");
    assert!(pages >= 8, "only {pages} pages were compared");
    assert!(offices >= 8, "only {offices} Word, Excel and PowerPoint files were compared part by part");
    // What each asked of LibreOffice (the stand-in): the same files, as often.
    let asked = |p: &Program| std::fs::read_to_string(p.base.join("mail").join("soffice.log")).unwrap_or_default();
    assert!(asked(&upstream).lines().count() >= 4, "the stand-in for LibreOffice was not asked: {}", asked(&upstream));
    if asked(&upstream) != asked(&ours) {
        different.push(format!("LibreOffice was asked other things\n=== upstream\n{}\n=== worktrail\n{}", asked(&upstream), asked(&ours)));
    }
    for sub in ["root", "out"] {
        let (mut theirs, mut mine) = (Vec::new(), Vec::new());
        let (a, b) = (upstream.base.join(sub), ours.base.join(sub));
        listing(&mut upstream, &a, sub, &mut theirs);
        listing(&mut ours, &b, sub, &mut mine);
        for (t, m) in theirs.iter().zip(mine.iter()) {
            if t != m {
                different.push(format!("on disk\n=== upstream\n{t}\n=== worktrail\n{m}"));
            }
        }
        if theirs.len() != mine.len() {
            different.push(format!("on disk under {sub}: upstream left {} entries, worktrail {}", theirs.len(), mine.len()));
        }
    }
    let shown = different.iter().take(12).cloned().collect::<Vec<_>>().join("\n\n");
    assert!(different.is_empty(), "{} difference(s) from upstream:\n\n{shown}", different.len());
    for base in [&upstream.base, &ours.base] {
        std::fs::remove_dir_all(base).unwrap();
    }
}
