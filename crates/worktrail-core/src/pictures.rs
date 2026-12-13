//! The pictures a document made by `doc make` may hold: PNG, JPEG and SVG files of the node, named as the
//! node's documents are named or by their path from the node's folder. An SVG (a diagram) is drawn to a PNG for
//! the file by the `Svg` port (on macOS Quick Look, which draws it as a browser does) and kept beside it.
//! Port of src/pictures.ts.

use crate::documents::read_documents;
use crate::errors::{Error, Result};
use crate::paths::{basename, is_absolute, join_tidy, relative};
use crate::ports::{Svg, ToolFailure};
use crate::store::TreeNode;
use crate::text::{js_re, norm};
use worktrail_office::picture::{Picture, crop_png_centre, raster_size, svg_size};

const QUICK_LOOK: &str = "/usr/bin/qlmanage";
/// The side of the square the drawing is made into, in pixels.
const SIDE: u32 = 2400;
const LARGEST: u64 = 20 * 1024 * 1024;

/// The file `name` means: a document of the node by its name, else a file under the node's folder.
fn picture_file(node: &TreeNode, name: &str) -> Result<String> {
    let documents = read_documents(node)?;
    let named: Vec<_> = documents.iter().filter(|d| norm(&d.name) == norm(name)).collect();
    if named.len() == 1 {
        return Ok(named[0].file.clone());
    }
    let file = if is_absolute(name) { join_tidy(name, "") } else { join_tidy(&node.dir, name) };
    let file = if file.len() > 1 { file.trim_end_matches('/').to_string() } else { file };
    let inside = relative(&node.dir, &file);
    if inside.is_empty() || inside.starts_with("..") || is_absolute(&inside) {
        return Err(Error::usage(format!("The picture \"{name}\" is not in \"{}\": name a document of the node or a file by its path from the node's folder.", node.path)));
    }
    if !std::fs::metadata(&file).is_ok_and(|m| m.is_file()) {
        return Err(Error::usage(format!("\"{}\" has no picture \"{name}\". Save it in the node first (an SVG diagram with doc write), then name it as doc list shows it.", node.path)));
    }
    Ok(file)
}

/// Draws an SVG file to a PNG as large as `SIDE` on its longer side. The outer failure is the tree's; the
/// inner one is the picture's (it cannot be used).
fn draw_svg(svg: &dyn Svg, file: &str, size: (f64, f64)) -> Result<std::result::Result<Vec<u8>, String>> {
    if !svg.available() {
        return Err(Error::usage(format!("An SVG picture is drawn for Word and PowerPoint by macOS's Quick Look ({QUICK_LOOK}), which this machine does not have. Use a PNG or JPEG picture.")));
    }
    let drawn = match svg.draw(file, SIDE) {
        Ok(Some(drawn)) => drawn,
        Ok(None) => return Err(Error::usage(format!("\"{}\" could not be drawn: Quick Look made no picture of it. Check that it is a well-formed SVG (one <svg> element with xmlns=\"http://www.w3.org/2000/svg\").", basename(file)))),
        Err(ToolFailure::TimedOut) => return Err(Error::internal(format!("\"{}\" could not be drawn: Quick Look took more than a minute.", basename(file)))),
        Err(ToolFailure::NotFound) => return Err(Error::internal(format!("\"{}\" could not be drawn: {QUICK_LOOK} could not be run.", basename(file)))),
        Err(ToolFailure::Failed(said)) => return Err(Error::internal(format!("\"{}\" could not be drawn: {said}", basename(file)))),
    };
    // The drawing is centred in a square: keep the drawing.
    let scale = f64::from(SIDE) / size.0.max(size.1);
    Ok(crop_png_centre(&drawn, size.0 * scale, size.1 * scale))
}

/// The picture `name` of the node, ready for a Word or PowerPoint file.
pub fn load_picture(svg: &dyn Svg, node: &TreeNode, name: &str) -> Result<Picture> {
    let file = picture_file(node, name)?;
    if std::fs::metadata(&file)?.len() > LARGEST {
        return Err(Error::usage(format!("The picture \"{name}\" is larger than 20 MB.")));
    }
    let data = std::fs::read(&file)?;
    let unusable = |why: String| Error::usage(format!("The picture \"{name}\" cannot be used: {why}."));
    let start = String::from_utf8_lossy(&data[..data.len().min(2000)]).into_owned();
    if js_re!(r"(?i)\.svg$").is_match(&file) || js_re!(r"(?i)^{S}*(<\?xml[^>]*>{S}*)?(<!--(?s:.)*?-->{S}*)*(<!DOCTYPE[^>]*>{S}*)?<svg(?-u:\b)").is_match(&start) {
        let size = svg_size(&String::from_utf8_lossy(&data)).map_err(unusable)?;
        let drawn = draw_svg(svg, &file, size)?.map_err(unusable)?;
        return Ok(Picture { data: drawn, kind: "png", width: size.0, height: size.1, svg: Some(data) });
    }
    let (kind, width, height) = raster_size(&data).map_err(unusable)?;
    Ok(Picture { data, kind, width, height, svg: None })
}
