//! The writers against upstream's: tests/vectors/ooxml.json holds what upstream's built code made of a set of
//! awkward inputs (test_scripts/make-ooxml-vectors.mjs writes it); the same inputs must give the same here,
//! part by part, but for the name of the program.

use serde_json::Value;
use worktrail_office::ooxml_write::{OfficeSpecError, block_json, empty_office_parts, markdown_blocks, office_parts, span_json, spans};
use worktrail_office::picture::{Picture, crop_png_centre, raster_size, svg_size};

fn vectors() -> Value {
    serde_json::from_str(include_str!("vectors/ooxml.json")).expect("the vectors are JSON")
}

fn pictures(name: &str) -> Result<Picture, OfficeSpecError> {
    let (width, height) = match name {
        "wide.png" => (2000.0, 500.0),
        "small.png" => (100.0, 50.0),
        "tall.jpg" => (300.0, 4000.0),
        "draw.svg" => (1000.0, 480.5),
        "a&b \"c\".png" => (640.0, 480.0),
        _ => return Err(OfficeSpecError(format!("There is no picture \"{name}\"."))),
    };
    Ok(Picture { data: format!("PIC:{name}").into_bytes(), kind: if name.ends_with(".jpg") { "jpeg" } else { "png" }, width, height, svg: name.ends_with(".svg").then(|| format!("<svg>{name}</svg>").into_bytes()) })
}

fn hex(data: &[u8]) -> String {
    data.iter().map(|b| format!("{b:02x}")).collect()
}

fn unhex(text: &str) -> Vec<u8> {
    (0..text.len() / 2).map(|i| u8::from_str_radix(&text[i * 2..i * 2 + 2], 16).unwrap()).collect()
}

/// Upstream's part with this program's name in it.
fn ours(text: &str) -> String {
    text.replace("<dc:creator>worktree</dc:creator>", "<dc:creator>worktrail</dc:creator>").replace("name=\"Worktree", "name=\"WorkTrail")
}

/// Where two texts first differ, with what is around it.
fn first_difference(a: &str, b: &str) -> String {
    let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
    let at = a.iter().zip(&b).position(|(x, y)| x != y).unwrap_or(a.len().min(b.len()));
    let around = |s: &[char]| s[at.saturating_sub(120)..(at + 120).min(s.len())].iter().collect::<String>();
    format!("at {at}\n  upstream: …{}…\n  here:     …{}…", around(&a), around(&b))
}

fn compare(what: &str, expected: &Value, made: Result<Vec<(String, Vec<u8>)>, OfficeSpecError>, different: &mut Vec<String>) {
    match (expected.get("error").and_then(Value::as_str), made) {
        (Some(error), Err(mine)) => {
            if error != mine.0 {
                different.push(format!("{what}\n  upstream refuses: {error}\n  here:             {}", mine.0));
            }
        }
        (Some(error), Ok(_)) => different.push(format!("{what}\n  upstream refuses ({error}); made here")),
        (None, Err(mine)) => different.push(format!("{what}\n  made upstream; refused here: {}", mine.0)),
        (None, Ok(parts)) => {
            let expected = expected["parts"].as_array().unwrap();
            let names = |all: &[String]| all.join(" ");
            let (theirs, mine): (Vec<String>, Vec<String>) = (expected.iter().map(|p| p[0].as_str().unwrap().to_string()).collect(), parts.iter().map(|p| p.0.clone()).collect());
            if theirs != mine {
                different.push(format!("{what}\n  parts upstream: {}\n  parts here:     {}", names(&theirs), names(&mine)));
                return;
            }
            for (part, (name, data)) in expected.iter().zip(&parts) {
                match &part[1] {
                    Value::String(text) => {
                        let (text, mine) = (ours(text), String::from_utf8_lossy(data).into_owned());
                        if text != mine {
                            different.push(format!("{what}: {name} {}", first_difference(&text, &mine)));
                        }
                    }
                    bytes => {
                        if bytes["hex"].as_str().unwrap() != hex(data) {
                            different.push(format!("{what}: {name} holds other bytes"));
                        }
                    }
                }
            }
        }
    }
}

/// The sum the script takes of a text (FNV-1a over its bytes).
fn sum(text: &str) -> u64 {
    let mut h: u32 = 0x811c9dc5;
    for byte in text.bytes() {
        h = (h ^ u32::from(byte)).wrapping_mul(0x01000193);
    }
    u64::from(h)
}

/// A value written as JavaScript's `JSON.stringify` writes it (no spaces), with the keys of every object in one
/// order, as the script writes what it sums.
fn compact(value: &Value) -> String {
    fn ordered(value: &Value) -> Value {
        match value {
            Value::Array(all) => Value::Array(all.iter().map(ordered).collect()),
            Value::Object(object) => {
                let mut keys: Vec<&String> = object.keys().collect();
                keys.sort();
                Value::Object(keys.into_iter().map(|key| (key.clone(), ordered(&object[key]))).collect())
            }
            other => other.clone(),
        }
    }
    serde_json::to_string(&ordered(value)).unwrap()
}

fn report(different: Vec<String>, of: usize) {
    assert!(different.is_empty(), "{} of {of} differ from upstream:\n\n{}", different.len(), different.iter().take(12).cloned().collect::<Vec<_>>().join("\n\n"));
}

#[test]
fn inline_markdown_is_read_as_upstream_reads_it() {
    let vectors = vectors();
    let cases = vectors["spans"].as_array().unwrap();
    let mut different = Vec::new();
    for case in cases {
        let text = case["in"].as_str().unwrap();
        let mine = Value::Array(spans(text, &Default::default()).iter().map(span_json).collect());
        if mine != case["out"] {
            different.push(format!("{text:?}\n  upstream: {}\n  here:     {mine}", case["out"]));
        }
    }
    report(different, cases.len());
}

#[test]
fn markdown_is_cut_into_blocks_as_upstream_cuts_it() {
    let vectors = vectors();
    let cases = vectors["blocks"].as_array().unwrap();
    let mut different = Vec::new();
    for case in cases {
        let text = case["in"].as_str().unwrap();
        let mine = Value::Array(markdown_blocks(text).iter().map(block_json).collect());
        if mine != case["out"] {
            different.push(format!("{text:?}\n  upstream: {}\n  here:     {mine}", case["out"]));
        }
    }
    report(different, cases.len());
}

#[test]
fn word_excel_and_powerpoint_files_have_upstream_s_parts() {
    let vectors = vectors();
    let files = vectors["files"].as_array().unwrap();
    assert!(files.iter().filter(|f| f.get("error").is_none()).count() >= 40, "the vectors hold too few files that were made");
    let mut different = Vec::new();
    for (n, file) in files.iter().enumerate() {
        let (format, source, title) = (file["format"].as_str().unwrap(), file["source"].as_str().unwrap(), file["title"].as_str().unwrap());
        let shown: String = source.chars().take(160).collect();
        // A number too large for a double: upstream reads Infinity and refuses the cell, the reader here refuses
        // the text. Both refuse; the words are their own (Issues - Pending Items.md).
        if source.contains("1e400") {
            assert!(file.get("error").is_some() && office_parts(format, source, title, &pictures, "NOW").is_err());
            continue;
        }
        compare(&format!("file {n} ({format}) {shown:?}"), file, office_parts(format, source, title, &pictures, "NOW"), &mut different);
    }
    for file in vectors["empty"].as_array().unwrap() {
        let format = file["format"].as_str().unwrap();
        compare(&format!("an empty {format}"), file, empty_office_parts(format, "Empty one", "NOW"), &mut different);
    }
    report(different, files.len() + 3);
}

#[test]
fn pictures_are_measured_and_cut_as_upstream_does() {
    let vectors = vectors();
    let mut different = Vec::new();
    for case in vectors["svgs"].as_array().unwrap() {
        let text = case["in"].as_str().unwrap();
        let same = match (svg_size(text), case["out"].get("error").and_then(Value::as_str)) {
            (Ok((w, h)), None) => case["out"]["width"].as_f64() == Some(w) && case["out"]["height"].as_f64() == Some(h),
            (Err(mine), Some(error)) => mine == error,
            _ => false,
        };
        if !same {
            different.push(format!("{text}\n  upstream: {}\n  here:     {:?}", case["out"], svg_size(text)));
        }
    }
    let rasters: Vec<Vec<u8>> = vectors["rasters"].as_array().unwrap().iter().map(|case| unhex(case["hex"].as_str().unwrap())).collect();
    for (case, data) in vectors["rasters"].as_array().unwrap().iter().zip(&rasters) {
        let same = match (raster_size(data), case["out"].get("error").and_then(Value::as_str)) {
            (Ok((kind, w, h)), None) => case["out"]["type"] == kind && case["out"]["width"].as_f64() == Some(w) && case["out"]["height"].as_f64() == Some(h),
            (Err(mine), Some(error)) => mine == error,
            _ => false,
        };
        if !same {
            different.push(format!("a picture of {} bytes\n  upstream: {}\n  here:     {:?}", data.len(), case["out"], raster_size(data)));
        }
    }
    // The middle of a PNG: the same pixels (the bytes of the file are another deflate's).
    for case in vectors["crops"].as_array().unwrap() {
        let cut = crop_png_centre(&rasters[case["picture"].as_u64().unwrap() as usize], case["width"].as_f64().unwrap(), case["height"].as_f64().unwrap()).unwrap();
        let (kind, w, h) = raster_size(&cut).unwrap();
        // Cropping to more than it has gives a picture back as it is: read its pixels through the cut of nothing.
        let idat: Vec<u8> = {
            let mut out = Vec::new();
            let mut p = 8;
            while p + 8 <= cut.len() {
                let length = u32::from_be_bytes([cut[p], cut[p + 1], cut[p + 2], cut[p + 3]]) as usize;
                if &cut[p + 4..p + 8] == b"IDAT" {
                    out.extend(&cut[p + 8..p + 8 + length]);
                }
                p += 12 + length;
            }
            out
        };
        let raw = miniz_oxide::inflate::decompress_to_vec_zlib(&idat).unwrap();
        // pHYs is not kept by a cut, so the size read back is in pixels only when the picture was cut.
        let size_same = (case["width"].as_u64(), case["height"].as_u64()) == (Some(w as u64), Some(h as u64)) || cut == rasters[case["picture"].as_u64().unwrap() as usize];
        if kind != "png" || !size_same || hex(&raw) != case["raw"].as_str().unwrap() {
            different.push(format!("the middle {}×{} of picture {}: {w}×{h} here, {}×{} upstream", case["width"], case["height"], case["picture"], case["width"], case["height"]));
        }
    }
    report(different, 30);
}

/// Thousands of texts and hundreds of diagrams from a seed, each compared by a sum of what upstream made of it:
/// for the inline scanner, the cutting into blocks and the layout, which are written by hand here.
#[test]
fn random_texts_and_diagrams_come_out_as_upstream_s() {
    let vectors = vectors();
    let mut different = Vec::new();
    let texts = vectors["randomSpans"].as_array().unwrap();
    for case in texts {
        let text = case[0].as_str().unwrap();
        let mine = Value::Array(spans(text, &Default::default()).iter().map(span_json).collect());
        if Some(sum(&compact(&mine))) != case[1].as_u64() {
            different.push(format!("inline {text:?}\n  here: {mine}"));
        }
    }
    let documents = vectors["randomBlocks"].as_array().unwrap();
    for case in documents {
        let text = case[0].as_str().unwrap();
        let mine = Value::Array(markdown_blocks(text).iter().map(block_json).collect());
        if Some(sum(&compact(&mine))) != case[1].as_u64() {
            different.push(format!("blocks {text:?}\n  here: {mine}"));
        }
    }
    let diagrams = vectors["randomDiagrams"].as_array().unwrap();
    assert!(texts.len() >= 4000 && documents.len() >= 2500 && diagrams.len() >= 400);
    for case in diagrams {
        let diagram = serde_json::to_string(&case["diagram"]).unwrap();
        let bullets = if case["bullets"] == true { "[\"text\"]" } else { "[]" };
        let slide = office_parts("pptx", &format!("{{\"slides\":[{{\"title\":\"D\",\"bullets\":{bullets},\"diagram\":{diagram}}}]}}"), "D", &pictures, "NOW");
        let word = office_parts("docx", &format!("```diagram\n{diagram}\n```\n"), "D", &pictures, "NOW");
        let part = |made: &Result<Vec<(String, Vec<u8>)>, OfficeSpecError>, name: &str| -> Option<(u64, u64)> {
            let text = String::from_utf8(made.as_ref().ok()?.iter().find(|p| p.0 == name)?.1.clone()).ok()?;
            Some((text.encode_utf16().count() as u64, sum(&text)))
        };
        let expected = |key: &str| Some((case[key][0].as_u64()?, case[key][1].as_u64()?));
        if part(&slide, "ppt/slides/slide1.xml") != expected("slide") || part(&word, "word/document.xml") != expected("word") {
            different.push(format!("diagram {diagram}\n  slide here {:?}, upstream {:?}; in Word here {:?}, upstream {:?}", part(&slide, "ppt/slides/slide1.xml"), expected("slide"), part(&word, "word/document.xml"), expected("word")));
        }
    }
    report(different, texts.len() + documents.len() + diagrams.len());
}
