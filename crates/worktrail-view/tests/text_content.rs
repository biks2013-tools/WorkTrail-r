//! Carried from app/Tests/WorktreeKitTests/WorktreeKitTests.swift (DocumentViewTests: long texts), and edge cases
//! checked against the Swift code.

use std::time::Instant;

use worktrail_view::document_view::DocumentView;
use worktrail_view::markup::{Markdown, MarkdownBlock};
use worktrail_view::text_content::TextContent;

fn swift_count(s: &str) -> usize {
    unicode_segmentation::UnicodeSegmentation::graphemes(s, true).count()
}

// BUG-039: what is asked while the user scrolls must not walk the whole text, and must hold for Greek.
#[test]
fn the_part_in_view_of_a_long_line_is_bounded_and_whole_characters() {
    let line = "Η στρατηγική ψηφιακού μετασχηματισμού. ".repeat(40_000);
    let started = Instant::now();
    for step in 0..100 {
        let _ = DocumentView::part(&line, step as f64 / 100.0, step as f64 / 100.0 + 0.01);
    }
    assert!(started.elapsed().as_secs_f64() < 2.0);
    let part = DocumentView::part(&line, 0.5, 0.5001);
    assert!(swift_count(&part) <= DocumentView::TEXT_LIMIT + 10);
    assert!(!part.contains('\u{FFFD}'));
    assert!(line.contains(&part.replace("\n[… cut]", "")));
    let greek = (1..=10).map(|n| format!("γραμμή {n}")).collect::<Vec<_>>().join("\n");
    let middle = DocumentView::part(&greek, 0.45, 0.55);
    assert!(middle.starts_with("γραμμή ") && (middle.contains("γραμμή 5") || middle.contains("γραμμή 6")));
    assert_eq!(DocumentView::part(&greek, 0.0, 1.0), greek);
}

#[test]
fn a_long_text_is_prepared_in_pieces_and_cut_only_when_drawn_whole() {
    // Markdown: every block stays, the long ones in pieces; nothing is cut.
    let items = (1..=150).map(|n| format!("- σημείο {n}")).collect::<Vec<_>>().join("\n");
    let rows = (1..=130).map(|n| format!("| {n} | x |")).collect::<Vec<_>>().join("\n");
    let markdown = TextContent::new("a.md", format!("# Τίτλος\n\n{items}\n\n| Α | Β |\n|---|---|\n{rows}\n"));
    assert!(!markdown.is_cut());
    let blocks = markdown.blocks.clone().unwrap_or_default();
    let lists: Vec<usize> = blocks.iter().filter_map(|b| if let MarkdownBlock::List(items) = b { Some(items.len()) } else { None }).collect();
    assert_eq!(lists, [60, 60, 30]);
    let tables: Vec<i64> = blocks
        .iter()
        .filter_map(|b| if let MarkdownBlock::Table { header, rows } = b { Some(if header == &["Α", "Β"] { rows.len() as i64 } else { -1 }) } else { None })
        .collect();
    assert_eq!(tables, [60, 60, 10]);
    assert_eq!(Markdown::pieces(Markdown::parse("- a\n- b")), Markdown::parse("- a\n- b"));
    // One huge block of code or of text: in pieces, with nothing lost and no character broken.
    let code = (1..=700).map(|n| format!("γραμμή {n} του κώδικα, αρκετά μακριά")).collect::<Vec<_>>().join("\n");
    let coded = Markdown::pieces(vec![MarkdownBlock::Code { language: "js".into(), text: code.clone() }]);
    assert_eq!(coded.len(), 3);
    assert_eq!(coded.iter().map(|b| if let MarkdownBlock::Code { text, .. } = b { text.as_str() } else { "" }).collect::<Vec<_>>().join("\n"), code);
    let sentence = "Η στρατηγική ψηφιακού μετασχηματισμού έχει πολλά βήματα. ";
    let long = sentence.repeat(500).trim_matches(' ').to_string();
    let paragraph = |b: &MarkdownBlock| if let MarkdownBlock::Paragraph(text) = b { text.clone() } else { "?".to_string() };
    let cut: Vec<String> = Markdown::pieces(vec![MarkdownBlock::Paragraph(long.clone())]).iter().map(paragraph).collect();
    assert!(cut.len() > 3 && cut.iter().all(|p| p.len() <= 8_000 && p.ends_with('.') && !p.contains('\u{FFFD}')));
    assert_eq!(cut.join(" "), long);
    let unbroken: Vec<String> = Markdown::pieces(vec![MarkdownBlock::Paragraph("ά".repeat(9_000))]).iter().map(paragraph).collect();
    assert!(unbroken.concat() == "ά".repeat(9_000) && unbroken.len() == 3);
    assert_eq!(
        Markdown::pieces(vec![MarkdownBlock::Paragraph(sentence.into()), MarkdownBlock::Code { language: String::new(), text: "a\nb".into() }]),
        vec![MarkdownBlock::Paragraph(sentence.into()), MarkdownBlock::Code { language: String::new(), text: "a\nb".into() }]
    );
    // Another text: drawn whole up to the limit, then its start, ended at a line or at a whole character.
    let small = TextContent::new("a.txt", "λίγο κείμενο");
    assert!(small.blocks.is_none() && !small.is_cut() && small.shown == "λίγο κείμενο");
    let lines = TextContent::with_draw_limit("a.json", "γραμμή\n".repeat(1000), 1000);
    assert!(lines.is_cut() && lines.shown.len() <= 1000 && lines.shown.ends_with("γραμμή\n"));
    let one = TextContent::with_draw_limit("a.txt", "ά".repeat(50_000), 30_001);
    assert!(one.is_cut() && one.shown == "ά".repeat(15_000));
    assert_eq!(swift_count(&one.text), 50_000);
}

#[test]
fn a_large_markdown_is_parsed_in_reasonable_time() {
    let section = "## Ενότητα\n\nΜια **παράγραφος** με `κώδικα` και [σύνδεσμο](http://example.com).\n\n- ένα\n- δύο\n\n| a | b |\n|---|---|\n| 1 | x |\n\n";
    let text = section.repeat(10_000);
    let started = Instant::now();
    let content = TextContent::new("big.md", text);
    assert_eq!(content.blocks.as_ref().map_or(0, Vec::len), 40_000);
    assert!(started.elapsed().as_secs_f64() < 20.0);
}

#[test]
fn the_part_in_view_is_widened_to_whole_lines() {
    let text = (1..=10).map(|n| format!("line {n}")).collect::<Vec<_>>().join("\n");
    let part = DocumentView::part(&text, 0.42, 0.58);
    assert!(part.starts_with("line "));
    assert!(!part.starts_with("ine"));
    assert!(part.contains("line 5") || part.contains("line 6"));
    assert!(!part.contains("line 1\n"));
    assert_eq!(DocumentView::part(&text, 0.0, 1.0), text);
    assert_eq!(DocumentView::part("", 0.0, 1.0), "");
}

// Edge cases. Every expected value below is what the Swift code gives (run on macOS).

#[test]
fn the_start_of_a_text_ends_at_a_whole_character_or_line() {
    // "e" + combining acute: never between the two.
    let c1 = TextContent::with_draw_limit("a.txt", "e\u{301}".repeat(30_000), 30_002);
    assert_eq!((c1.shown.len(), c1.is_cut()), (30_000, true));
    let c2 = TextContent::with_draw_limit("a.txt", "ab\r\n".repeat(1000), 1001);
    assert_eq!((c2.shown.len(), c2.shown.ends_with("\r\n")), (1000, true));
    let c3 = TextContent::with_draw_limit("x.MARKDOWN", "# a", 1);
    assert_eq!(c3.blocks, Some(vec![MarkdownBlock::Heading(1, "a".into())]));
    assert!(!c3.is_cut());
    let c4 = TextContent::with_draw_limit("a.txt", "", 0);
    assert!(!c4.is_cut() && c4.shown.is_empty());
    let c5 = TextContent::with_draw_limit("a.txt", "👍🏽".repeat(10), 13);
    assert_eq!(c5.shown.chars().count(), 2);
}

#[test]
fn a_file_is_read_as_foundation_reads_it() {
    assert_eq!(TextContent::from_bytes("a.txt", b"\xEF\xBB\xBFhello").text, "hello");
    assert_eq!(TextContent::from_bytes("a.txt", b"ok\xFF").text, "");
    assert_eq!(TextContent::read("a.txt", "/nonexistent/worktrail-va/missing.txt").text, "");
}

#[test]
fn long_blocks_are_cut_as_in_swift() {
    // "\r\n" is one Character: a CRLF code block is not cut into lines.
    let crlf = (1..=400).map(|n| format!("line {n} of the code body")).collect::<Vec<_>>().join("\r\n");
    assert_eq!(Markdown::pieces(vec![MarkdownBlock::Code { language: String::new(), text: crlf }]).len(), 1);
    let lf = (1..=400).map(|n| format!("line {n} of the code body")).collect::<Vec<_>>().join("\n");
    assert_eq!(Markdown::pieces(vec![MarkdownBlock::Code { language: String::new(), text: lf }]).len(), 2);
    let quote = Markdown::parse(&(1..=130).map(|n| format!("> - {n}")).collect::<Vec<_>>().join("\n"));
    let pieces = Markdown::pieces(quote);
    assert_eq!(pieces.len(), 1);
    let MarkdownBlock::Quote(inner) = &pieces[0] else { panic!("a quote") };
    assert_eq!(inner.len(), 3);
    let sizes = |blocks: Vec<MarkdownBlock>| blocks.iter().map(|b| if let MarkdownBlock::Paragraph(t) = b { t.len() as i64 } else { -1 }).collect::<Vec<_>>();
    assert_eq!(sizes(Markdown::pieces_with(vec![MarkdownBlock::Paragraph("abc def\n".repeat(2000))], 60, 300, 5000)), [4999, 4999, 4999, 999]);
    assert_eq!(sizes(Markdown::pieces(vec![MarkdownBlock::Paragraph("Α.Β ".repeat(3000))])), [7997, 7997, 2003]);
    // With no place to cut, the cut is at a whole scalar, not a whole Character: the second part starts with the
    // combining mark (as in Swift).
    let parts = Markdown::pieces(vec![MarkdownBlock::Paragraph("e\u{301}".repeat(3000))]);
    let described: Vec<String> = parts
        .iter()
        .map(|b| if let MarkdownBlock::Paragraph(t) = b { format!("{}/{}", t.len(), t.chars().next().map_or(0, |c| c as u32)) } else { String::new() })
        .collect();
    assert_eq!(described, ["7999/101", "1001/769"]);
}
