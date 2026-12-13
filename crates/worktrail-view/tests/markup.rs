//! Carried from app/Tests/WorktreeKitTests/WorktreeKitTests.swift, and edge cases checked against the Swift code.

use worktrail_view::markup::{CodeLanguage, CodeToken, CodeTokenKind, EmailBody, Markdown, MarkdownBlock, MarkdownListItem};

fn item(depth: usize, marker: &str, text: &str, checked: Option<bool>) -> MarkdownListItem {
    MarkdownListItem { depth, marker: marker.to_string(), text: text.to_string(), checked }
}

#[test]
fn markdown_is_read_as_blocks() {
    let blocks = Markdown::parse("# Τίτλος\n\nΜια **παράγραφος**\nσε δύο γραμμές.\n\n- ένα\n  - μέσα\n- [x] έγινε\n1. πρώτο\n\n> παράθεση\n> - σημείο\n\n| Α | Β |\n|---|---|\n| 1 | 2 |\n\n---\n```ts\nconst a = 1;\n```\n");
    assert_eq!(
        blocks,
        vec![
            MarkdownBlock::Heading(1, "Τίτλος".into()),
            MarkdownBlock::Paragraph("Μια **παράγραφος**\nσε δύο γραμμές.".into()),
            MarkdownBlock::List(vec![
                item(0, "•", "ένα", None),
                item(1, "•", "μέσα", None),
                item(0, "•", "έγινε", Some(true)),
                item(0, "1.", "πρώτο", None),
            ]),
            MarkdownBlock::Quote(vec![MarkdownBlock::Paragraph("παράθεση".into()), MarkdownBlock::List(vec![item(0, "•", "σημείο", None)])]),
            MarkdownBlock::Table { header: vec!["Α".into(), "Β".into()], rows: vec![vec!["1".into(), "2".into()]] },
            MarkdownBlock::Rule,
            MarkdownBlock::Code { language: "ts".into(), text: "const a = 1;".into() },
        ]
    );
}

#[test]
fn code_is_split_into_comments_strings_keywords_and_numbers() {
    let ts = CodeLanguage::named("app.ts").expect("TypeScript");
    let tokens = ts.tokens("// σχόλιο\nconst n: number = 42; /* b */ let s = `a ${n}` + 'x';");
    assert_eq!(tokens.first(), Some(&CodeToken { text: "// σχόλιο".into(), kind: CodeTokenKind::Comment }));
    assert_eq!(tokens.iter().filter(|t| t.kind == CodeTokenKind::Keyword).map(|t| t.text.as_str()).collect::<Vec<_>>(), ["const", "number", "let"]);
    assert_eq!(tokens.iter().filter(|t| t.kind == CodeTokenKind::String).map(|t| t.text.as_str()).collect::<Vec<_>>(), ["`a ${n}`", "'x'"]);
    assert!(tokens.contains(&CodeToken { text: "42".into(), kind: CodeTokenKind::Number }));
    assert!(tokens.contains(&CodeToken { text: "/* b */".into(), kind: CodeTokenKind::Comment }));
    assert_eq!(tokens.iter().map(|t| t.text.as_str()).collect::<String>(), "// σχόλιο\nconst n: number = 42; /* b */ let s = `a ${n}` + 'x';");
    assert!(CodeLanguage::named("main.js").is_some() && CodeLanguage::named("View.tsx").is_some() && CodeLanguage::named("notes.txt").is_none());
}

#[test]
fn an_emails_text_is_split_by_depth_of_quoting() {
    let text = "Συμφωνώ.\n\nFrom: Άννα <anna@example.com>\nSent: Monday\nTo: Me\n\nΗ προσφορά.\n> παλιότερο\n>> ακόμα πιο παλιό";
    assert_eq!(EmailBody::segments(text).iter().map(|s| s.level).collect::<Vec<_>>(), [0, 1, 2, 3]);
    assert_eq!(EmailBody::segments(text).first().map(|s| s.text.as_str()), Some("Συμφωνώ."));
    assert_eq!(EmailBody::segments("Hi\n\nOn Mon, 2 Nov 2026, Anna wrote:\n> first").iter().map(|s| s.level).collect::<Vec<_>>(), [0, 1, 2]);
    assert_eq!(EmailBody::segments("From: is a word here\nnothing else").iter().map(|s| s.level).collect::<Vec<_>>(), [0]);
}

// Edge cases. Every expected value below is what the Swift code gives (run on macOS), written in the same
// notation by the Swift harness and by `render` here.

fn esc(s: &str) -> String {
    s.replace('\r', "␍").replace('\n', "⏎")
}

fn render(block: &MarkdownBlock) -> String {
    match block {
        MarkdownBlock::Heading(level, text) => format!("H{level}({})", esc(text)),
        MarkdownBlock::Paragraph(text) => format!("P({})", esc(text)),
        MarkdownBlock::List(items) => format!(
            "L[{}]",
            items
                .iter()
                .map(|i| format!("{}{}({}){}", i.depth, i.marker, esc(&i.text), match i.checked { None => "", Some(true) => "+", Some(false) => "-" }))
                .collect::<Vec<_>>()
                .join(",")
        ),
        MarkdownBlock::Quote(inner) => format!("Q[{}]", inner.iter().map(render).collect::<Vec<_>>().join(";")),
        MarkdownBlock::Code { language, text } => format!("C{language}({})", esc(text)),
        MarkdownBlock::Table { header, rows } => format!(
            "T{}",
            std::iter::once(header).chain(rows).map(|row| row.iter().map(|c| esc(c)).collect::<Vec<_>>().join("|")).collect::<Vec<_>>().join("/")
        ),
        MarkdownBlock::Rule => "R".to_string(),
    }
}

#[test]
fn markdown_edge_cases_are_read_as_in_swift() {
    for (input, expected) in [
        ("", ""),
        ("a\r\nb\r\n\r\n# T\r\n", "P(a⏎b) § H1(T)"),
        ("1) one\n2) two", "L[01.(one),02.(two)]"),
        ("- [ ] [x] both", "L[0•(both)+]"),
        ("一. ichi", "L[0一.(ichi)]"),
        ("### Title ###", "H3(Title)"),
        ("#NoSpace", "P(#NoSpace)"),
        ("* * *", "R"),
        ("- - -", "R"),
        ("```\ncode\n", "C(code⏎)"),
        ("> a\n>\n> b", "Q[P(a);P(b)]"),
        ("|a|b|\n|-|-|\n|1|2|3|\n|4|", "Ta|b/1|2/4|"),
        ("- a\n\n- b\n  continued\nnext", "L[0•(a),0•(b continued)] § P(next)"),
        ("~~~ ΣΑΣ\nx\n~~~", "Cσασ(x)"),
        (">\u{301} not a quote", "P(>\u{301} not a quote)"),
        ("e\u{301}\n- x", "P(e\u{301}) § L[0•(x)]"),
        ("😀 emoji | x\n|---|---|\n| 👍🏽 | é |", "T😀 emoji|x/👍🏽|é"),
        ("x\r\r\ny", "P(x␍⏎y)"),
        ("\t- tab\n        - eight", "L[0•(tab),1•(eight)]"),
        ("10. ten\n1234567890. big", "L[010.(ten)] § P(1234567890. big)"),
        ("- a\n> q", "L[0•(a)] § Q[P(q)]"),
        ("para\n| a | b |\n|---|---|", "P(para) § Ta|b"),
        ("#\u{301} x", "P(#\u{301} x)"),
        ("# C#", "H1(C)"),
        ("- a\n\u{301}- b", "L[0•(a)] § P(\u{301}- b)"),
        ("| a |\u{FE0F} b |\n|---|---|\n| 1 | 2 |", "Ta |\u{FE0F} b/1"),
    ] {
        let got = Markdown::parse(input).iter().map(render).collect::<Vec<_>>().join(" § ");
        assert_eq!(got, expected, "{input:?}");
    }
}

#[test]
fn code_edge_cases_are_coloured_as_in_swift() {
    let kind = |k: CodeTokenKind| match k {
        CodeTokenKind::Plain => "p",
        CodeTokenKind::Keyword => "k",
        CodeTokenKind::String => "s",
        CodeTokenKind::Comment => "c",
        CodeTokenKind::Number => "n",
    };
    for (name, code, expected) in [
        // An unclosed string takes the line's end with it.
        ("swift", "let x = \"unterminated\nnext", "k(let)·p( x = )·s(\"unterminated⏎)·p(next)"),
        // "\r\n" is one Character, not "\n": the comment runs on.
        ("a.ts", "// c\r\nlet a", "c(// c␍⏎let a)"),
        ("sql", "SELECT * FROM t -- c", "k(SELECT)·p( * )·k(FROM)·p( t )·c(-- c)"),
        ("x.ts", "x = 1.5e3; $y _z", "p(x = )·n(1.5e3)·p(; $y _z)"),
        ("html", "<!-- c --> <a href='x'>", "c(<!-- c -->)·p( <a href=)·s('x')·p(>)"),
        ("x.ts", "a👍🏽b é1 \"e\\\"q\" `m\nl`", "p(a👍🏽b é1 )·s(\"e\\\"q\")·p( )·s(`m⏎l`)"),
        ("x.ts", "/* abc", "c(/* abc)"),
        ("py", "def f(): return 'a\\'b' # σχόλιο", "k(def)·p( f(): )·k(return)·p( )·s('a\\'b')·p( )·c(# σχόλιο)"),
        ("x.ts", "x = ٣ + 一", "p(x = ٣ + 一)"),
    ] {
        let language = CodeLanguage::named(name).expect("a language");
        let got = language.tokens(code).iter().map(|t| format!("{}({})", kind(t.kind), esc(&t.text))).collect::<Vec<_>>().join("·");
        assert_eq!(got, expected, "{code:?}");
    }
    for (name, expected) in [
        ("Makefile", None),
        ("SQL", Some("SQL")),
        (".bashrc", None),
        ("PY", Some("Python")),
        ("a.Json", Some("JSON")),
        ("x/y.rs", Some("Code")),
        ("notes.MD", None),
        ("README", None),
    ] {
        assert_eq!(CodeLanguage::named(name).map(|l| l.name), expected.map(str::to_string), "{name}");
    }
}

#[test]
fn email_quoting_edge_cases_are_split_as_in_swift() {
    for (input, expected) in [
        ("", ""),
        ("a\r\n> b\r\n>> c", "0:a § 1:b § 2:c"),
        ("Hi\n-----Original Message-----\nFrom: x\nold", "0:Hi § 1:-----Original Message-----⏎From: x⏎old"),
        ("Στις Δευτ, ο Νίκος έγραψε:\n> παλιό", "1:Στις Δευτ, ο Νίκος έγραψε: § 2:παλιό"),
        ("**From:** A\n**Sent:** B\nbody", "1:**From:** A⏎**Sent:** B⏎body"),
        ("> > a\n>>b", "2:a⏎b"),
        ("ok\n\n-----Αρχικό μήνυμα-----\nπαλιό", "0:ok § 1:-----Αρχικό μήνυμα-----⏎παλιό"),
        ("Από: Άννα\nΘέμα: Χ\nκείμενο", "1:Από: Άννα⏎Θέμα: Χ⏎κείμενο"),
        ("From: A\n\n\n\n\nSent: late", "0:From: A⏎⏎⏎⏎⏎Sent: late"),
        // Decomposed Greek matches the labels, as Swift's canonical equivalence does.
        ("Απο\u{301}: Άννα\nΘε\u{301}μα: Χ\nκείμενο", "1:Απο\u{301}: Άννα⏎Θε\u{301}μα: Χ⏎κείμενο"),
        ("ok\n-----Αρχικο\u{301} μήνυμα-----\nold", "0:ok § 1:-----Αρχικο\u{301} μήνυμα-----⏎old"),
    ] {
        let got = EmailBody::segments(input).iter().map(|s| format!("{}:{}", s.level, esc(&s.text))).collect::<Vec<_>>().join(" § ");
        assert_eq!(got, expected, "{input:?}");
    }
}

#[test]
fn notes_are_entries_by_their_dated_headings() {
    use worktrail_view::markup::NoteEntry;
    let notes = "# Έργο\n\n## 2026-12-12 19:52\nΠρώτη.\n\n- [x] NDA\n\n## 2026-12-13 08:00\nΔεύτερη\n";
    let entries = NoteEntry::parse(notes);
    assert_eq!(entries.len(), 2);
    assert_eq!(entries[0], NoteEntry { heading: "2026-12-12 19:52".into(), text: "Πρώτη.\n\n- [x] NDA".into() });
    assert_eq!(entries[1].text, "Δεύτερη");
    // Text before any heading, and a title that is not first, are kept.
    assert_eq!(NoteEntry::parse("loose\n# Not a title"), [NoteEntry { heading: String::new(), text: "loose\n# Not a title".into() }]);
    assert!(NoteEntry::parse("# Only a title\n").is_empty());
}

#[test]
fn a_long_markdown_text_is_cut_on_blank_lines_outside_code() {
    use worktrail_view::markup::markdown_pieces;
    let text = "# A\n\npara one\n\n```\ncode\n\nstill code\n```\n\npara two\n";
    let pieces = markdown_pieces(text, 5);
    assert_eq!(pieces.concat(), text, "nothing lost or added");
    assert!(pieces.iter().all(|piece| piece.matches("```").count() % 2 == 0), "{pieces:?}");
    assert_eq!(pieces.len(), 4, "{pieces:?}");
    assert_eq!(markdown_pieces(text, 10_000), [text]);
    assert_eq!(markdown_pieces("", 10), [""]);
}

#[test]
fn a_very_long_paragraph_or_code_block_is_cut_anyway() {
    use worktrail_view::markup::markdown_pieces;
    let paragraph: String = (0..100).map(|n| format!("line {n}\n")).collect();
    let pieces = markdown_pieces(&paragraph, 10);
    assert!(pieces.len() > 1 && pieces.iter().all(|piece| piece.len() <= 10 * 16 + 20), "{}", pieces.len());
    assert_eq!(pieces.concat(), paragraph);
    let code = format!("```\n{paragraph}```\n");
    let pieces = markdown_pieces(&code, 10);
    assert!(pieces.len() > 1);
    assert!(pieces.iter().all(|piece| piece.matches("```").count() == 2), "each piece is a whole code block: {pieces:?}");
}
