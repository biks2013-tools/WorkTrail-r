//! Pictures for the Office files `ooxml_write` makes: what kind a file is, how large it is drawn, and cutting a
//! PNG to a part of itself (a rendering of an SVG comes back centred in a square). Port of upstream's
//! `src/lib/picture.ts`.

use crate::js::{jre, round, to_number};
use crate::zip::crc32;

#[derive(Debug, Clone)]
pub struct Picture {
    /// What goes into the file and is shown: PNG or JPEG bytes.
    pub data: Vec<u8>,
    /// "png" or "jpeg".
    pub kind: &'static str,
    /// Its size in CSS pixels (96 to the inch), which fixes its shape and its natural size on the page.
    pub width: f64,
    pub height: f64,
    /// The SVG it was drawn from, kept beside it so that Office draws it sharp at any size.
    pub svg: Option<Vec<u8>>,
}

/// Why a picture cannot be used: the end of a sentence ("it is not a PNG file").
pub type PictureError = String;

/// A length of an SVG (`width="12cm"`) in CSS pixels; none for a percentage or nothing.
fn svg_length(value: Option<&str>) -> Option<f64> {
    let m = jre!(r"^{S}*([0-9.]+){S}*(px|pt|pc|mm|cm|in)?{S}*$").captures(value.unwrap_or(""))?;
    let n = to_number(&m[1]);
    let per = match m.get(2).map_or("px", |unit| unit.as_str()) {
        "pt" => 96.0 / 72.0,
        "pc" => 16.0,
        "mm" => 96.0 / 25.4,
        "cm" => 96.0 / 2.54,
        "in" => 96.0,
        _ => 1.0,
    };
    (n.is_finite() && n > 0.0).then_some(n * per)
}

/// The size an SVG asks for: its width and height, else its viewBox.
pub fn svg_size(text: &str) -> Result<(f64, f64), PictureError> {
    let Some(tag) = jre!(r"(?i)<svg(?-u:\b)[^>]*>").find(text).map(|m| m.as_str()) else { return Err("it has no <svg> element".to_string()) };
    let attr = |name: &str| -> Option<String> {
        regex::Regex::new(&format!(r#"(?i){S}{name}{S}*={S}*["']([^"']*)["']"#, S = crate::js::JS_S)).expect("the pattern is valid").captures(tag).map(|m| m[1].to_string())
    };
    let view = attr("viewBox").unwrap_or_default();
    let numbers: Vec<f64> = jre!(r"[{S},]+").replace_all(crate::js::trim(&view), " ").split(' ').map(to_number).collect();
    // `[\s,]+` is a class in upstream's pattern; here the separators were made one space first.
    let boxed = (numbers.len() == 4 && numbers.iter().all(|n| n.is_finite()) && numbers[2] > 0.0 && numbers[3] > 0.0).then(|| (numbers[2], numbers[3]));
    let width = svg_length(attr("width").as_deref());
    let height = svg_length(attr("height").as_deref());
    match (width, height, boxed) {
        (Some(w), Some(h), _) => Ok((w, h)),
        (Some(w), None, Some((bw, bh))) => Ok((w, (w * bh) / bw)),
        (None, Some(h), Some((bw, bh))) => Ok(((h * bw) / bh, h)),
        (None, None, Some(size)) => Ok(size),
        _ => Err("its <svg> element says no size: it needs a viewBox (\"0 0 1000 480\") or a width and a height".to_string()),
    }
}

const PNG_SIGNATURE: [u8; 8] = [0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a];

fn be32(data: &[u8], at: usize) -> u32 {
    data.get(at..at + 4).map_or(0, |b| u32::from_be_bytes([b[0], b[1], b[2], b[3]]))
}

fn be16(data: &[u8], at: usize) -> u32 {
    data.get(at..at + 2).map_or(0, |b| u32::from(u16::from_be_bytes([b[0], b[1]])))
}

fn png_chunks(data: &[u8]) -> Result<Vec<(String, &[u8])>, PictureError> {
    if data.len() < 24 || data[..8] != PNG_SIGNATURE {
        return Err("it is not a PNG file".to_string());
    }
    let mut chunks = Vec::new();
    let mut p = 8;
    while p + 8 <= data.len() {
        let length = be32(data, p) as usize;
        let kind: String = data[p + 4..p + 8].iter().map(|b| char::from(*b)).collect();
        chunks.push((kind, &data[(p + 8).min(data.len())..(p + 8).saturating_add(length).min(data.len())]));
        p = p.saturating_add(12).saturating_add(length);
    }
    Ok(chunks)
}

/// The kind and the size of a PNG or JPEG in CSS pixels, by the pixels to the inch it states (96 when none).
pub fn raster_size(data: &[u8]) -> Result<(&'static str, f64, f64), PictureError> {
    if data.len() >= 8 && data[..8] == PNG_SIGNATURE {
        let chunks = png_chunks(data)?;
        let Some(head) = chunks.iter().find(|c| c.0 == "IHDR").map(|c| c.1) else { return Err("it is a PNG file without a header".to_string()) };
        // pHYs: pixels per metre; a picture made at twice the density is drawn at half its pixels.
        let phys = chunks.iter().find(|c| c.0 == "pHYs").map(|c| c.1);
        let scale = match phys {
            Some(phys) if phys.get(8) == Some(&1) && be32(phys, 0) > 0 => 96.0 / (f64::from(be32(phys, 0)) * 0.0254),
            _ => 1.0,
        };
        return Ok(("png", f64::from(be32(head, 0)) * scale, f64::from(be32(head, 4)) * scale));
    }
    if data.len() >= 2 && data[0] == 0xff && data[1] == 0xd8 {
        let mut p = 2;
        while p + 9 < data.len() {
            if data[p] != 0xff {
                break;
            }
            let marker = data[p + 1];
            // The frame headers (SOF0–SOF15, but not the tables that share the range) carry the size.
            if (0xc0..=0xcf).contains(&marker) && ![0xc4, 0xc8, 0xcc].contains(&marker) {
                return Ok(("jpeg", f64::from(be16(data, p + 7)), f64::from(be16(data, p + 5))));
            }
            p += 2 + be16(data, p + 2) as usize;
        }
        return Err("it is a JPEG file whose size cannot be read".to_string());
    }
    Err("it is not a PNG, JPEG or SVG picture".to_string())
}

fn chunk(kind: &str, body: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(12 + body.len());
    out.extend((body.len() as u32).to_be_bytes());
    out.extend(kind.as_bytes());
    out.extend(body);
    let crc = crc32(&out[4..]);
    out.extend(crc.to_be_bytes());
    out
}

/// The middle of a PNG, `width` × `height` pixels of it, as a new PNG. For 8-bit pictures that are not
/// interlaced (what the rendering of an SVG gives); another one is returned as it is. The pixels are upstream's;
/// the bytes of the file are not (another deflate).
pub fn crop_png_centre(data: &[u8], width: f64, height: f64) -> Result<Vec<u8>, PictureError> {
    let chunks = png_chunks(data)?;
    let Some(head) = chunks.iter().find(|c| c.0 == "IHDR").map(|c| c.1).filter(|head| head.len() >= 13) else { return Err("it is a PNG file without a header".to_string()) };
    let (w, h, depth, colour, interlace) = (be32(head, 0) as usize, be32(head, 4) as usize, head[8], head[9], head[12]);
    let channels = match colour {
        0 => 1,
        2 => 3,
        4 => 2,
        6 => 4,
        _ => 0,
    };
    if depth != 8 || interlace != 0 || channels == 0 || (width >= w as f64 && height >= h as f64) {
        return Ok(data.to_vec());
    }
    let bpp = channels;
    let stride = w * bpp;
    let packed: Vec<u8> = chunks.iter().filter(|c| c.0 == "IDAT").flat_map(|c| c.1.iter().copied()).collect();
    let raw = miniz_oxide::inflate::decompress_to_vec_zlib(&packed).map_err(|_| "it is a PNG file whose pixels cannot be read".to_string())?;
    if raw.len() < h * (stride + 1) {
        return Err("it is a PNG file whose pixels cannot be read".to_string());
    }
    let mut pixels = vec![0u8; h * stride];
    for y in 0..h {
        let filter = raw[y * (stride + 1)];
        let line = &raw[y * (stride + 1) + 1..(y + 1) * (stride + 1)];
        for x in 0..stride {
            let a = if x >= bpp { i32::from(pixels[y * stride + x - bpp]) } else { 0 };
            let b = if y > 0 { i32::from(pixels[(y - 1) * stride + x]) } else { 0 };
            let c = if y > 0 && x >= bpp { i32::from(pixels[(y - 1) * stride + x - bpp]) } else { 0 };
            let predicted = match filter {
                1 => a,
                2 => b,
                3 => (a + b) >> 1,
                4 => {
                    let p = a + b - c;
                    let (pa, pb, pc) = ((p - a).abs(), (p - b).abs(), (p - c).abs());
                    if pa <= pb && pa <= pc { a } else if pb <= pc { b } else { c }
                }
                _ => 0,
            };
            pixels[y * stride + x] = ((i32::from(line[x]) + predicted) & 0xff) as u8;
        }
    }
    let cw = w.min(round(width).max(1.0) as usize);
    let ch = h.min(round(height).max(1.0) as usize);
    let left = (w - cw) / 2;
    let top = (h - ch) / 2;
    let mut cut = vec![0u8; ch * (cw * bpp + 1)];
    for y in 0..ch {
        let from = (top + y) * stride + left * bpp;
        cut[y * (cw * bpp + 1) + 1..(y + 1) * (cw * bpp + 1)].copy_from_slice(&pixels[from..from + cw * bpp]);
    }
    let mut new_head = head.to_vec();
    new_head[0..4].copy_from_slice(&(cw as u32).to_be_bytes());
    new_head[4..8].copy_from_slice(&(ch as u32).to_be_bytes());
    let mut out = PNG_SIGNATURE.to_vec();
    out.extend(chunk("IHDR", &new_head));
    out.extend(chunk("IDAT", &miniz_oxide::deflate::compress_to_vec_zlib(&cut, 6)));
    out.extend(chunk("IEND", &[]));
    Ok(out)
}
