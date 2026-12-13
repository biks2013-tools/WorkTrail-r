//! A diagram on a slide or in a Word document, drawn with Office's own shapes: boxes with text and connectors
//! glued to them, so the user moves and restyles them in PowerPoint or Word (there, one group in the line of the
//! text). The description names the boxes and the arrows; the places are worked out here (steps along the
//! direction, by the arrows), unless every box gives col and row. Lanes are bands along the direction (who does
//! each step); layers are bands across it (the tiers of an architecture). An arrow that would run through a box,
//! or over the arrow coming back, goes around by a channel beside the boxes.
//!
//! Port of upstream's `src/lib/office-diagram.ts`. The arithmetic is kept in upstream's order, in the same
//! floating-point numbers, so that every place comes out the same.

use crate::js::{self, len16, number, round, slice16};
use crate::ooxml_write::{Made, Span, esc, spans, wrong};
use serde_json::{Map, Value};

const SHAPES: [(&str, &str); 5] = [("box", "rect"), ("round", "roundRect"), ("ellipse", "ellipse"), ("diamond", "diamond"), ("cylinder", "can")];

/// Where the shapes go: a slide (colours of its theme, so a change of theme carries them) or a Word document
/// (which has no theme: plain colours).
#[derive(Clone, Copy, PartialEq)]
enum Pen {
    Slide,
    Word,
}

#[derive(Clone, Copy)]
struct Tone {
    scheme: &'static str,
    hex: &'static str,
}

const BG: Tone = Tone { scheme: "bg1", hex: "FFFFFF" };
const TX: Tone = Tone { scheme: "tx1", hex: "000000" };
const TX2: Tone = Tone { scheme: "tx2", hex: "1F3864" };
const BG2: Tone = Tone { scheme: "bg2", hex: "E7E6E6" };

/// Fill, line and text colours by name; without a line, the line is the fill, darker.
const COLORS: [(&str, Tone, Option<Tone>, Tone); 8] = [
    ("blue", Tone { scheme: "accent1", hex: "2F5496" }, None, BG),
    ("orange", Tone { scheme: "accent2", hex: "ED7D31" }, None, BG),
    ("gray", Tone { scheme: "accent3", hex: "A5A5A5" }, None, TX),
    ("yellow", Tone { scheme: "accent4", hex: "FFC000" }, None, TX),
    ("lightblue", Tone { scheme: "accent5", hex: "5B9BD5" }, None, BG),
    ("green", Tone { scheme: "accent6", hex: "70AD47" }, None, BG),
    ("light", BG2, None, TX),
    ("white", BG, Some(TX2), TX),
];

/// A colour of DrawingML; `mods` are its children (darker, lighter, see-through).
fn clr(pen: Pen, tone: Tone, mods: &str) -> String {
    let (name, tag) = if pen == Pen::Slide { ("a:schemeClr", format!("a:schemeClr val=\"{}\"", tone.scheme)) } else { ("a:srgbClr", format!("a:srgbClr val=\"{}\"", tone.hex)) };
    if mods.is_empty() { format!("<{tag}/>") } else { format!("<{tag}>{mods}</{name}>") }
}

const DARKER: &str = "<a:lumMod val=\"75000\"/>";
const MAX_NODES: usize = 30;

#[derive(Debug, Clone)]
struct Node {
    id: String,
    text: String,
    shape: &'static str,
    color: &'static str,
    lane: Option<String>,
    layer: Option<String>,
    col: Option<usize>,
    row: Option<usize>,
}

#[derive(Debug, Clone)]
struct Edge {
    from: String,
    to: String,
    label: Option<String>,
    dashed: bool,
    arrow: &'static str,
}

#[derive(Debug, Clone)]
pub struct DiagramSpec {
    right: bool,
    nodes: Vec<Node>,
    edges: Vec<Edge>,
    /// The lanes in order; empty when no box names one.
    lanes: Vec<String>,
    /// The layers in order; empty when no box names one.
    layers: Vec<String>,
}

fn record<'a>(value: Option<&'a Value>, what: &str) -> Made<&'a Map<String, Value>> {
    match value.and_then(Value::as_object) {
        Some(object) => Ok(object),
        None => wrong(format!("{what} must be a JSON object.")),
    }
}

fn given<'a>(object: &'a Map<String, Value>, key: &str) -> Option<&'a Value> {
    object.get(key).filter(|v| !v.is_null())
}

fn one_of(value: Option<&Value>, allowed: &[&'static str], fallback: &'static str, what: &str) -> Made<&'static str> {
    match value.filter(|v| !v.is_null()) {
        None => Ok(fallback),
        Some(value) => match value.as_str().and_then(|text| allowed.iter().find(|a| **a == text)) {
            Some(found) => Ok(found),
            None => wrong(format!("{what} is one of: {}.", allowed.join(", "))),
        },
    }
}

/// Reads and checks a slide's "diagram"; `where_` names the slide in errors.
pub fn diagram_spec(value: Option<&Value>, where_: &str) -> Made<DiagramSpec> {
    let d = record(value, &format!("{where_}: \"diagram\""))?;
    let right = one_of(d.get("direction"), &["right", "down"], "right", &format!("{where_}: the diagram's \"direction\""))? == "right";
    let Some(raw_nodes) = d.get("nodes").and_then(Value::as_array).filter(|nodes| !nodes.is_empty()) else { return wrong(format!("{where_}: the diagram needs \"nodes\": a list of {{\"id\", \"text\"}}.")) };
    if raw_nodes.len() > MAX_NODES {
        return wrong(format!("{where_}: the diagram has {} boxes; a slide holds at most {MAX_NODES}. Split it over slides.", raw_nodes.len()));
    }
    let shapes: Vec<&'static str> = SHAPES.iter().map(|s| s.0).collect();
    let colors: Vec<&'static str> = COLORS.iter().map(|c| c.0).collect();
    let mut ids: Vec<String> = Vec::new();
    let mut nodes = Vec::new();
    for (i, raw) in raw_nodes.iter().enumerate() {
        let n = record(Some(raw), &format!("{where_}: box {} of the diagram", i + 1))?;
        let Some(id) = n.get("id").and_then(Value::as_str).filter(|id| !id.is_empty()) else { return wrong(format!("{where_}: box {} of the diagram needs an \"id\".", i + 1)) };
        if ids.iter().any(|known| known == id) {
            return wrong(format!("{where_}: two boxes of the diagram have the id \"{id}\"."));
        }
        ids.push(id.to_string());
        let what = format!("{where_}: box \"{id}\"");
        if n.get("text").is_some_and(|text| !text.is_string()) {
            return wrong(format!("{what}: \"text\" must be text."));
        }
        for key in ["lane", "layer"] {
            if given(n, key).is_some_and(|v| !v.is_string()) {
                return wrong(format!("{what}: \"{key}\" must be text."));
            }
        }
        let place = |key: &str| -> Made<Option<usize>> {
            match given(n, key) {
                None => Ok(None),
                Some(v) => match v.as_f64().filter(|v| v.fract() == 0.0 && *v >= 1.0 && *v <= MAX_NODES as f64) {
                    Some(v) => Ok(Some(v as usize)),
                    None => wrong(format!("{what}: \"{key}\" is a whole number from 1.")),
                },
            }
        };
        let text_of = |key: &str| given(n, key).and_then(Value::as_str).map(str::to_string);
        nodes.push(Node {
            id: id.to_string(),
            text: n.get("text").and_then(Value::as_str).unwrap_or(id).to_string(),
            shape: one_of(n.get("shape"), &shapes, "round", &format!("{what}: \"shape\""))?,
            color: one_of(n.get("color"), &colors, "blue", &format!("{what}: \"color\""))?,
            lane: text_of("lane"),
            layer: text_of("layer"),
            col: place("col")?,
            row: place("row")?,
        });
    }
    let placed = nodes.iter().filter(|n| n.col.is_some() && n.row.is_some()).count();
    if nodes.iter().any(|n| n.col.is_none() != n.row.is_none()) || (placed != 0 && placed != nodes.len()) {
        return wrong(format!("{where_}: give \"col\" and \"row\" to every box of the diagram, or to none."));
    }
    if placed > 0 {
        let mut taken: Vec<((usize, usize), &str)> = Vec::new();
        for n in &nodes {
            let key = (n.col.unwrap_or(0), n.row.unwrap_or(0));
            if let Some((_, other)) = taken.iter().find(|(k, _)| *k == key) {
                return wrong(format!("{where_}: boxes \"{other}\" and \"{}\" are both at col {}, row {}.", n.id, key.0, key.1));
            }
            taken.push((key, &n.id));
        }
    }
    let no_edges = Vec::new();
    let raw_edges = match given(d, "edges") {
        None => &no_edges,
        Some(edges) => match edges.as_array() {
            Some(edges) => edges,
            None => return wrong(format!("{where_}: the diagram's \"edges\" must be a list of {{\"from\", \"to\"}}.")),
        },
    };
    let mut edges = Vec::new();
    for (i, raw) in raw_edges.iter().enumerate() {
        let e = record(Some(raw), &format!("{where_}: arrow {} of the diagram", i + 1))?;
        for key in ["from", "to"] {
            if !e.get(key).and_then(Value::as_str).is_some_and(|id| ids.iter().any(|known| known == id)) {
                let shown = given(e, key).map_or("null".to_string(), Value::to_string);
                return wrong(format!("{where_}: arrow {} of the diagram: \"{key}\" must be the id of a box ({shown} is not).", i + 1));
            }
        }
        let (from, to) = (e["from"].as_str().unwrap_or(""), e["to"].as_str().unwrap_or(""));
        if from == to {
            return wrong(format!("{where_}: arrow {} of the diagram goes from \"{from}\" to itself.", i + 1));
        }
        if given(e, "label").is_some_and(|label| !label.is_string()) {
            return wrong(format!("{where_}: arrow {} of the diagram: \"label\" must be text.", i + 1));
        }
        edges.push(Edge {
            from: from.to_string(),
            to: to.to_string(),
            label: given(e, "label").and_then(Value::as_str).filter(|label| !label.is_empty()).map(str::to_string),
            dashed: one_of(e.get("style"), &["solid", "dashed"], "solid", &format!("{where_}: arrow {} of the diagram: \"style\"", i + 1))? == "dashed",
            arrow: one_of(e.get("arrow"), &["end", "both", "none"], "end", &format!("{where_}: arrow {} of the diagram: \"arrow\"", i + 1))?,
        });
    }
    let bands = |key: &str| -> Made<Vec<String>> {
        let mut names: Vec<String> = Vec::new();
        if let Some(listed) = given(d, &format!("{key}s")) {
            match listed.as_array().map(|all| all.iter().map(Value::as_str).collect::<Option<Vec<&str>>>()) {
                Some(Some(listed)) => {
                    for l in listed {
                        if !names.iter().any(|n| n == l) {
                            names.push(l.to_string());
                        }
                    }
                }
                _ => return wrong(format!("{where_}: the diagram's \"{key}s\" must be a list of names.")),
            }
        }
        let band_of = |n: &Node| if key == "lane" { n.lane.clone() } else { n.layer.clone() };
        for n in &nodes {
            if let Some(band) = band_of(n).filter(|band| !names.contains(band)) {
                names.push(band);
            }
        }
        if !names.is_empty() && placed > 0 {
            return wrong(format!("{where_}: a diagram has {key}s or \"col\" and \"row\", not both."));
        }
        if !names.is_empty() && nodes.iter().any(|n| band_of(n).is_none()) {
            return wrong(format!("{where_}: when the diagram has {key}s, every box names its \"{key}\"."));
        }
        Ok(names)
    };
    let lanes = bands("lane")?;
    let layers = bands("layer")?;
    if !lanes.is_empty() && !layers.is_empty() {
        return wrong(format!("{where_}: a diagram has lanes (along its direction) or layers (across it), not both."));
    }
    Ok(DiagramSpec { right, nodes, edges, lanes, layers })
}

struct Placed {
    /// The box, by its place among the nodes.
    node: usize,
    /// Place along the direction and across it, in cells (the centre of the box is at +0.5).
    along: f64,
    across: f64,
}

struct Band {
    name: String,
    start: f64,
    size: f64,
}

struct Layout {
    placed: Vec<Placed>,
    along_count: f64,
    across_count: f64,
    /// Lanes (cells across the direction) or layers (cells along it), with where each starts and how many cells
    /// it takes.
    bands: Vec<Band>,
    bands_across: bool,
    /// The step of each node, by its place among the nodes.
    step: Vec<f64>,
}

/// The step of each box: one after the furthest box that points to it; arrows that close a loop do not count.
fn steps(spec: &DiagramSpec) -> Vec<usize> {
    let index = |id: &str| spec.nodes.iter().position(|n| n.id == id).expect("a known box");
    let mut out: Vec<Vec<usize>> = vec![Vec::new(); spec.nodes.len()];
    for e in &spec.edges {
        out[index(&e.from)].push(index(&e.to));
    }
    let mut forward: Vec<(usize, usize)> = Vec::new();
    let mut state = vec![0u8; spec.nodes.len()];
    fn visit(id: usize, out: &[Vec<usize>], state: &mut [u8], forward: &mut Vec<(usize, usize)>) {
        state[id] = 1;
        for to in &out[id] {
            if state[*to] == 1 {
                continue; // closes a loop
            }
            forward.push((id, *to));
            if state[*to] == 0 {
                visit(*to, out, state, forward);
            }
        }
        state[id] = 2;
    }
    for n in 0..spec.nodes.len() {
        if state[n] == 0 {
            visit(n, &out, &mut state, &mut forward);
        }
    }
    let mut step = vec![0usize; spec.nodes.len()];
    for _ in 0..spec.nodes.len() {
        let mut moved = false;
        for (a, b) in &forward {
            if step[*b] < step[*a] + 1 {
                step[*b] = step[*a] + 1;
                moved = true;
            }
        }
        if !moved {
            break;
        }
    }
    step
}

fn layout(spec: &DiagramSpec) -> Layout {
    if spec.nodes[0].col.is_some() {
        // Placed by hand: col runs left to right and row top to bottom, whatever the direction.
        let place = |n: &Node| (n.col.unwrap_or(1) as f64 - 1.0, n.row.unwrap_or(1) as f64 - 1.0);
        let placed: Vec<Placed> = spec.nodes.iter().enumerate().map(|(node, n)| if spec.right { Placed { node, along: place(n).0, across: place(n).1 } } else { Placed { node, along: place(n).1, across: place(n).0 } }).collect();
        return Layout {
            along_count: placed.iter().map(|p| p.along).fold(f64::MIN, f64::max) + 1.0,
            across_count: placed.iter().map(|p| p.across).fold(f64::MIN, f64::max) + 1.0,
            bands: Vec::new(),
            bands_across: true,
            step: placed.iter().map(|p| p.along).collect(),
            placed,
        };
    }
    let layered = !spec.layers.is_empty();
    let position_in = |names: &[String], name: &Option<String>| name.as_ref().and_then(|name| names.iter().position(|n| n == name)).unwrap_or(0);
    let step: Vec<usize> = if layered { spec.nodes.iter().map(|n| position_in(&spec.layers, &n.layer)).collect() } else { steps(spec) };
    let count = if layered { spec.layers.len() } else { step.iter().copied().max().unwrap_or(0) + 1 };
    let mut ranks: Vec<Vec<usize>> = vec![Vec::new(); count];
    for n in 0..spec.nodes.len() {
        ranks[step[n]].push(n);
    }
    // Order inside each step by where the neighbours are, to keep arrows from crossing.
    let mut position = vec![0.0f64; spec.nodes.len()];
    for r in &ranks {
        for (i, n) in r.iter().enumerate() {
            position[*n] = i as f64 - (r.len() as f64 - 1.0) / 2.0;
        }
    }
    let index = |id: &str| spec.nodes.iter().position(|n| n.id == id).expect("a known box");
    let mut neighbours: Vec<Vec<usize>> = vec![Vec::new(); spec.nodes.len()];
    for e in &spec.edges {
        neighbours[index(&e.from)].push(index(&e.to));
        neighbours[index(&e.to)].push(index(&e.from));
    }
    let lane = |n: usize| position_in(&spec.lanes, &spec.nodes[n].lane);
    for sweep in 0..6 {
        let order: Vec<usize> = if sweep % 2 == 0 { (0..count).collect() } else { (0..count).rev().collect() };
        for r in order {
            let side: i64 = if sweep % 2 == 0 { r as i64 - 1 } else { r as i64 + 1 };
            let weight = |n: usize| {
                let near: Vec<usize> = neighbours[n].iter().copied().filter(|id| step[*id] as i64 == side).collect();
                if near.is_empty() { position[n] } else { near.iter().fold(0.0, |sum, id| sum + position[*id]) / near.len() as f64 }
            };
            let weights: Vec<(usize, f64)> = ranks[r].iter().map(|n| (*n, weight(*n))).collect();
            let weight_of = |n: usize| weights.iter().find(|w| w.0 == n).map_or(0.0, |w| w.1);
            ranks[r].sort_by(|a, b| lane(*a).cmp(&lane(*b)).then_with(|| (weight_of(*a) - weight_of(*b)).partial_cmp(&0.0).unwrap_or(std::cmp::Ordering::Equal)));
            let len = ranks[r].len() as f64;
            for (i, n) in ranks[r].iter().enumerate() {
                position[*n] = i as f64 - (len - 1.0) / 2.0;
            }
        }
    }
    let step: Vec<f64> = step.iter().map(|s| *s as f64).collect();
    if spec.lanes.is_empty() {
        let widest = ranks.iter().map(Vec::len).max().unwrap_or(0) as f64;
        let mut placed = Vec::new();
        for (along, r) in ranks.iter().enumerate() {
            for (i, node) in r.iter().enumerate() {
                placed.push(Placed { node: *node, along: along as f64, across: (widest - r.len() as f64) / 2.0 + i as f64 });
            }
        }
        return Layout { placed, along_count: count as f64, across_count: widest, bands: spec.layers.iter().enumerate().map(|(start, name)| Band { name: name.clone(), start: start as f64, size: 1.0 }).collect(), bands_across: false, step };
    }
    let in_lane = |r: &[usize], name: &str| -> Vec<usize> { r.iter().copied().filter(|n| spec.nodes[*n].lane.as_deref() == Some(name)).collect() };
    let mut bands = Vec::new();
    let mut start = 0.0;
    for name in &spec.lanes {
        let size = ranks.iter().map(|r| in_lane(r, name).len()).max().unwrap_or(0).max(1) as f64;
        bands.push(Band { name: name.clone(), start, size });
        start += size;
    }
    let mut placed = Vec::new();
    for (along, r) in ranks.iter().enumerate() {
        for band in &bands {
            let inside = in_lane(r, &band.name);
            for (i, node) in inside.iter().enumerate() {
                placed.push(Placed { node: *node, along: along as f64, across: band.start + (band.size - inside.len() as f64) / 2.0 + i as f64 });
            }
        }
    }
    Layout { placed, along_count: count as f64, across_count: start, bands, bands_across: true, step }
}

/// x, y, width, height (EMU).
pub type Area = (f64, f64, f64, f64);

struct Box_ {
    id: usize,
    node: usize,
    x: f64,
    y: f64,
    cx: f64,
    cy: f64,
}

const PT: f64 = 12700.0;
const SIZES: [f64; 9] = [1800.0, 1600.0, 1400.0, 1200.0, 1100.0, 1000.0, 900.0, 800.0, 700.0];

/// The largest text size (hundredths of a point) at which the text is expected to fit the box, no word cut in two.
fn fit_size(text: &str, cx: f64, cy: f64, shape: &str, pad: f64, largest: f64) -> f64 {
    let usable = match shape {
        "diamond" => 0.62,
        "ellipse" => 0.72,
        _ => 0.92,
    };
    let clean = text.replace(['*', '_', '`'], "");
    let lines: Vec<&str> = clean.split('\n').collect();
    // `l.split(/\s+/)`: the words, and an empty one where the line starts or ends with white space.
    let longest = lines.iter().flat_map(|l| l.split(js::is_space)).map(len16).max().unwrap_or(0) as f64;
    for size in SIZES.iter().filter(|s| **s <= largest) {
        let per_line = ((cx * usable - pad) / ((size / 100.0) * PT * 0.6)).floor();
        if per_line < longest {
            continue;
        }
        let needed = lines.iter().fold(0.0, |sum, l| sum + js::max(1.0, (len16(l) as f64 / per_line).ceil()));
        if needed * (size / 100.0) * PT * 1.2 <= cy * usable {
            return *size;
        }
    }
    SIZES[SIZES.len() - 1]
}

struct Line<'a> {
    text: &'a str,
    /// Hundredths of a point.
    size: f64,
    color: Tone,
    bold: bool,
}

fn shown(s: &Span) -> String {
    match s.link.as_deref().filter(|link| !link.is_empty()) {
        Some(link) => format!("{} ({link})", s.text),
        None => s.text.clone(),
    }
}

/// The text of a shape, each line of it a centred paragraph: DrawingML on a slide, Word's own paragraphs in a
/// document.
fn text_body(pen: Pen, line: Option<&Line>, body_pr: &str) -> String {
    let lines: Vec<&str> = line.map_or(Vec::new(), |line| line.text.split('\n').collect());
    let plain = Span::default();
    if pen == Pen::Slide {
        let mut paragraphs = String::new();
        if let Some(line) = line {
            let size = number(line.size);
            for text in &lines {
                let r: String = spans(text, &plain)
                    .iter()
                    .map(|s| format!("<a:r><a:rPr lang=\"el-GR\" sz=\"{size}\"{}{} dirty=\"0\"><a:solidFill>{}</a:solidFill></a:rPr><a:t>{}</a:t></a:r>", if s.bold || line.bold { " b=\"1\"" } else { "" }, if s.italic { " i=\"1\"" } else { "" }, clr(pen, line.color, ""), esc(&shown(s))))
                    .collect();
                paragraphs.push_str(&format!("<a:p><a:pPr algn=\"ctr\"/>{}</a:p>", if r.is_empty() { format!("<a:endParaRPr lang=\"el-GR\" sz=\"{size}\"/>") } else { r }));
            }
        }
        return format!("<p:txBody><a:bodyPr {body_pr}/><a:lstStyle/>{}</p:txBody>", if paragraphs.is_empty() { "<a:p><a:endParaRPr lang=\"el-GR\"/></a:p>".to_string() } else { paragraphs });
    }
    let mut paragraphs = String::new();
    if let Some(line) = line {
        let size = number(round(line.size / 50.0));
        for text in &lines {
            let r: String = spans(text, &plain)
                .iter()
                .map(|s| format!("<w:r><w:rPr><w:noProof/>{}{}<w:color w:val=\"{}\"/><w:sz w:val=\"{size}\"/><w:szCs w:val=\"{size}\"/></w:rPr><w:t xml:space=\"preserve\">{}</w:t></w:r>", if s.bold || line.bold { "<w:b/>" } else { "" }, if s.italic { "<w:i/>" } else { "" }, line.color.hex, esc(&shown(s))))
                .collect();
            paragraphs.push_str(&format!("<w:p><w:pPr><w:spacing w:before=\"0\" w:after=\"0\" w:line=\"240\" w:lineRule=\"auto\"/><w:jc w:val=\"center\"/></w:pPr>{r}</w:p>"));
        }
    }
    format!("{}<wps:bodyPr {body_pr}><a:noAutofit/></wps:bodyPr>", if paragraphs.is_empty() { String::new() } else { format!("<wps:txbx><w:txbxContent>{paragraphs}</w:txbxContent></wps:txbx>") })
}

fn at(x: f64, y: f64, cx: f64, cy: f64, flip: &str) -> String {
    format!("<a:xfrm{flip}><a:off x=\"{}\" y=\"{}\"/><a:ext cx=\"{}\" cy=\"{}\"/></a:xfrm>", number(round(x)), number(round(y)), number(round(cx)), number(round(cy)))
}

/// A shape: `sp_pr` is its place, geometry and look; `glue` the boxes a connector is tied to.
fn shape(pen: Pen, id: usize, name: &str, sp_pr: &str, text: &str, glue: Option<&str>) -> String {
    let name = esc(name);
    if pen == Pen::Slide {
        return match glue {
            None => format!("<p:sp><p:nvSpPr><p:cNvPr id=\"{id}\" name=\"{name}\"/><p:cNvSpPr/><p:nvPr/></p:nvSpPr><p:spPr>{sp_pr}</p:spPr>{text}</p:sp>"),
            Some(glue) => format!("<p:cxnSp><p:nvCxnSpPr><p:cNvPr id=\"{id}\" name=\"{name}\"/><p:cNvCxnSpPr>{glue}</p:cNvCxnSpPr><p:nvPr/></p:nvCxnSpPr><p:spPr>{sp_pr}</p:spPr></p:cxnSp>"),
        };
    }
    format!(
        "<wps:wsp><wps:cNvPr id=\"{id}\" name=\"{name}\"/>{}<wps:spPr>{sp_pr}</wps:spPr>{}</wps:wsp>",
        match glue {
            None => "<wps:cNvSpPr/>".to_string(),
            Some(glue) => format!("<wps:cNvCnPr>{glue}</wps:cNvCnPr>"),
        },
        if text.is_empty() { "<wps:bodyPr/>" } else { text }
    )
}

/// A shape with text: `look` is the inside of spPr after the geometry.
#[allow(clippy::too_many_arguments)]
fn text_shape(pen: Pen, id: usize, name: &str, geometry: &str, place: Area, look: &str, line: Option<&Line>, body_pr: &str) -> String {
    shape(pen, id, name, &format!("{}<a:prstGeom prst=\"{geometry}\"><a:avLst/></a:prstGeom>{look}", at(place.0, place.1, place.2, place.3, "")), &text_body(pen, line, body_pr), None)
}

#[derive(Clone, Copy, PartialEq)]
enum Side {
    Top,
    Left,
    Bottom,
    Right,
}

/// The number PowerPoint gives each side's connection point, by shape, so a connector stays glued when its box
/// moves.
fn site(shape: &str, side: Side) -> usize {
    let at = |top, left, bottom, right| match side {
        Side::Top => top,
        Side::Left => left,
        Side::Bottom => bottom,
        Side::Right => right,
    };
    match shape {
        "ellipse" => at(0, 2, 4, 6),
        "cylinder" => at(1, 2, 3, 4),
        _ => at(0, 1, 2, 3),
    }
}

fn point(b: &Box_, side: Side) -> (f64, f64) {
    match side {
        Side::Top => (b.x + b.cx / 2.0, b.y),
        Side::Bottom => (b.x + b.cx / 2.0, b.y + b.cy),
        Side::Left => (b.x, b.y + b.cy / 2.0),
        Side::Right => (b.x + b.cx, b.y + b.cy / 2.0),
    }
}

/// The sides an arrow leaves and enters by: across the gap between the boxes when there is one.
fn sides(a: &Box_, b: &Box_, right: bool) -> (Side, Side) {
    let by_x = if b.x >= a.x + a.cx { Some((Side::Right, Side::Left)) } else if a.x >= b.x + b.cx { Some((Side::Left, Side::Right)) } else { None };
    let by_y = if b.y >= a.y + a.cy { Some((Side::Bottom, Side::Top)) } else if a.y >= b.y + b.cy { Some((Side::Top, Side::Bottom)) } else { None };
    // The gap along the diagram's direction first: a diagram that runs down joins bottoms to tops.
    if let Some(gap) = if right { by_x.or(by_y) } else { by_y.or(by_x) } {
        return gap;
    }
    if (b.x - a.x).abs() >= (b.y - a.y).abs() {
        if b.x > a.x { (Side::Right, Side::Left) } else { (Side::Left, Side::Right) }
    } else if b.y > a.y {
        (Side::Bottom, Side::Top)
    } else {
        (Side::Top, Side::Bottom)
    }
}

/// Whether the straight line from p to q runs through the box (Liang–Barsky).
fn crosses(p: (f64, f64), q: (f64, f64), b: &Box_) -> bool {
    let (mut t0, mut t1) = (0.0f64, 1.0f64);
    let d = (q.0 - p.0, q.1 - p.1);
    for (dir, room) in [(-d.0, p.0 - b.x), (d.0, b.x + b.cx - p.0), (-d.1, p.1 - b.y), (d.1, b.y + b.cy - p.1)] {
        if dir == 0.0 {
            if room < 0.0 {
                return false;
            }
            continue;
        }
        let t = room / dir;
        if dir < 0.0 {
            t0 = t0.max(t);
        } else {
            t1 = t1.min(t);
        }
        if t0 > t1 {
            return false;
        }
    }
    true
}

/// A line through the points, with the arrow's look, as a free shape (Office has no connector that goes around).
fn polyline(pen: Pen, id: usize, name: &str, points: &[(f64, f64)], line: &str) -> String {
    let x = points.iter().map(|p| p.0).fold(f64::INFINITY, f64::min);
    let y = points.iter().map(|p| p.1).fold(f64::INFINITY, f64::min);
    let w = round(points.iter().map(|p| p.0).fold(f64::NEG_INFINITY, f64::max) - x).max(1.0);
    let h = round(points.iter().map(|p| p.1).fold(f64::NEG_INFINITY, f64::max) - y).max(1.0);
    let pt = |p: &(f64, f64)| format!("<a:pt x=\"{}\" y=\"{}\"/>", number(round(p.0 - x)), number(round(p.1 - y)));
    let rest: String = points[1..].iter().map(|p| format!("<a:lnTo>{}</a:lnTo>", pt(p))).collect();
    shape(
        pen,
        id,
        name,
        &format!("{}<a:custGeom><a:avLst/><a:gdLst/><a:ahLst/><a:cxnLst/><a:rect l=\"0\" t=\"0\" r=\"r\" b=\"b\"/><a:pathLst><a:path w=\"{}\" h=\"{}\" fill=\"none\"><a:moveTo>{}</a:moveTo>{rest}</a:path></a:pathLst></a:custGeom><a:noFill/>{line}", at(x, y, w, h, ""), number(w), number(h), pt(&points[0])),
        "",
        None,
    )
}

const ARROW: &str = "<a:lumMod val=\"65000\"/><a:lumOff val=\"35000\"/>";

/// The diagram's shapes for a slide's shape tree, in `area`; ids start at `first_id`.
pub fn diagram_shapes(spec: &DiagramSpec, area: Area, first_id: usize) -> String {
    draw(Pen::Slide, spec, area, first_id)
}

/// Content width of the Word page (A4, 2.54 cm margins), in EMU.
const WORD_WIDTH: f64 = 5731510.0;

/// The diagram as a paragraph of a Word document: one group of shapes in the line of the text, as wide as the
/// page's text and as tall as its rows need. `number_` tells the drawings of a document apart.
pub fn diagram_paragraph(spec: &DiagramSpec, number_: usize) -> String {
    let l = layout(spec);
    let rows = if spec.right { l.across_count } else { l.along_count };
    let cols = if spec.right { l.along_count } else { l.across_count };
    // A narrow diagram (a few boxes one under the other) does not take the whole width.
    let cx = WORD_WIDTH.min((cols * 1900000.0).max(2600000.0));
    let cy = 7400000.0f64.min((rows * if spec.right { 1000000.0 } else { 1050000.0 }).max(1300000.0));
    let (w, h) = (number(cx), number(cy));
    format!(
        "<w:p><w:pPr><w:spacing w:before=\"120\" w:after=\"120\"/><w:jc w:val=\"center\"/></w:pPr><w:r><w:drawing><wp:inline distT=\"0\" distB=\"0\" distL=\"0\" distR=\"0\"><wp:extent cx=\"{w}\" cy=\"{h}\"/><wp:effectExtent l=\"0\" t=\"0\" r=\"0\" b=\"0\"/><wp:docPr id=\"{id}\" name=\"Diagram {number_}\"/><wp:cNvGraphicFramePr/><a:graphic xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\"><a:graphicData uri=\"http://schemas.microsoft.com/office/word/2010/wordprocessingGroup\"><wpg:wgp><wpg:cNvGrpSpPr/><wpg:grpSpPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"{w}\" cy=\"{h}\"/><a:chOff x=\"0\" y=\"0\"/><a:chExt cx=\"{w}\" cy=\"{h}\"/></a:xfrm></wpg:grpSpPr>{}</wpg:wgp></a:graphicData></a:graphic></wp:inline></w:drawing></w:r></w:p>",
        draw(Pen::Word, spec, (0.0, 0.0, cx, cy), number_ * 1000 + 1),
        id = number_ * 1000
    )
}

fn draw(pen: Pen, spec: &DiagramSpec, area: Area, first_id: usize) -> String {
    let l = layout(spec);
    let right = spec.right;
    let slide = pen == Pen::Slide;
    // Bands lie flat (names in a strip on the left) or stand (names in a strip on top).
    let flat = l.bands_across == right;
    let strip = if l.bands.is_empty() { 0.0 } else if flat { 1250000.0f64.min(area.2 * 0.16) } else { 330000.0 };
    let inner: Area = if flat { (area.0 + strip, area.1, area.2 - strip, area.3) } else { (area.0, area.1 + strip, area.2, area.3 - strip) };
    let cols = if right { l.along_count } else { l.across_count };
    let rows = if right { l.across_count } else { l.along_count };
    let cell_x = inner.2 / cols;
    let cell_y = inner.3 / rows;
    // Room between boxes for the arrows: more along the direction, where the labels sit.
    let cx = (cell_x * if right { if slide { 0.66 } else { 0.74 } } else { 0.8 }).min(2700000.0);
    let cy = (cell_y * if right { 0.7 } else { 0.58 }).min(1150000.0);
    let mut id = first_id;
    let mut boxes: Vec<Box_> = Vec::new();
    for p in &l.placed {
        let col = if right { p.along } else { p.across };
        let row = if right { p.across } else { p.along };
        // A diamond holds text only in its middle, so it is drawn larger.
        let grow = if spec.nodes[p.node].shape == "diamond" { 1.3 } else { 1.0 };
        let w = (cx * grow).min(cell_x * 0.92);
        let h = (cy * grow).min(cell_y * 0.92);
        boxes.push(Box_ { id, node: p.node, x: inner.0 + (col + 0.5) * cell_x - w / 2.0, y: inner.1 + (row + 0.5) * cell_y - h / 2.0, cx: w, cy: h });
        id += 1;
    }
    let node = |b: &Box_| &spec.nodes[b.node];
    let box_of = |id: &str| boxes.iter().find(|b| spec.nodes[b.node].id == id).expect("a box for every node");
    // One text size for the diagram, as far as it goes; a box whose text needs less takes less.
    let fits: Vec<f64> = boxes.iter().map(|b| fit_size(&node(b).text, b.cx, b.cy, node(b).shape, if slide { 100000.0 } else { 50000.0 }, if slide { 1800.0 } else { 1100.0 })).collect();
    let common = fits.iter().copied().fold(f64::INFINITY, f64::min).max(if slide { 1100.0 } else { 900.0 });
    let mut out = String::new();
    for (i, band) in l.bands.iter().enumerate() {
        let x = if flat { area.0 } else { inner.0 + band.start * cell_x };
        let y = if flat { inner.1 + band.start * cell_y } else { area.1 };
        let w = if flat { area.2 } else { band.size * cell_x };
        let h = if flat { band.size * cell_y } else { area.3 };
        let fill = if i % 2 == 0 { format!("<a:solidFill>{}</a:solidFill>", clr(pen, BG2, "<a:alpha val=\"45000\"/>")) } else { "<a:noFill/>".to_string() };
        out.push_str(&text_shape(pen, id, &format!("Band {}", band.name), "rect", (x, y, w, h), &format!("{fill}<a:ln w=\"6350\"><a:solidFill>{}</a:solidFill></a:ln>", clr(pen, BG2, DARKER)), None, ""));
        id += 1;
        out.push_str(&text_shape(
            pen,
            id,
            &format!("Band name {}", band.name),
            "rect",
            (x, y, if flat { strip } else { w }, if flat { h } else { strip }),
            "<a:noFill/><a:ln><a:noFill/></a:ln>",
            Some(&Line { text: &band.name, size: if slide { 1200.0 } else { 900.0 }, color: TX2, bold: true }),
            "wrap=\"square\" lIns=\"45720\" tIns=\"45720\" rIns=\"45720\" bIns=\"45720\" anchor=\"ctr\"",
        ));
        id += 1;
    }
    let mut labels = String::new();
    // Along the direction (u) and across it (v), whichever way the diagram runs.
    let u0 = |b: &Box_| if right { b.x } else { b.y };
    let u1 = |b: &Box_| if right { b.x + b.cx } else { b.y + b.cy };
    let v0 = |b: &Box_| if right { b.y } else { b.x };
    let v1 = |b: &Box_| if right { b.y + b.cy } else { b.x + b.cx };
    let xy = |u: f64, v: f64| if right { (u, v) } else { (v, u) };
    let gap_u = (if right { cell_x } else { cell_y }) - (if right { cx } else { cy });
    let gap_v = (if right { cell_y } else { cell_x }) - (if right { cy } else { cx });
    let step_of = |b: &Box_| l.step[b.node];
    let mut around = 0usize;
    for (i, e) in spec.edges.iter().enumerate() {
        let a = box_of(&e.from);
        let b = box_of(&e.to);
        let (from, to) = sides(a, b, right);
        let (x1, y1) = point(a, from);
        let (x2, y2) = point(b, to);
        let ends = format!("{}{}", if e.arrow == "both" { "<a:headEnd type=\"triangle\" w=\"med\" len=\"med\"/>" } else { "" }, if e.arrow == "none" { "" } else { "<a:tailEnd type=\"triangle\" w=\"med\" len=\"med\"/>" });
        let line = format!("<a:ln w=\"{}\"><a:solidFill>{}</a:solidFill>{}<a:round/>{ends}</a:ln>", if slide { 15875 } else { 12700 }, clr(pen, TX, ARROW), if e.dashed { "<a:prstDash val=\"dash\"/>" } else { "" });
        let other = |o: &Box_| o.id != a.id && o.id != b.id;
        let blocked = boxes.iter().any(|o| other(o) && crosses((x1, y1), (x2, y2), o)) || spec.edges[..i].iter().any(|o| o.from == e.to && o.to == e.from);
        let mut middle = ((x1 + x2) / 2.0, (y1 + y2) / 2.0);
        if blocked {
            let shift = (around % 3) as f64 * 70000.0;
            around += 1;
            let (sa, sb) = (step_of(a), step_of(b));
            let points = if sa == sb {
                // In the same step: out towards the next step, along the gap, and back in.
                let u = u1(a).max(u1(b)) + gap_u * 0.3 + shift;
                [xy(u1(a), (v0(a) + v1(a)) / 2.0), xy(u, (v0(a) + v1(a)) / 2.0), xy(u, (v0(b) + v1(b)) / 2.0), xy(u1(b), (v0(b) + v1(b)) / 2.0)]
            } else {
                // Across steps: by a channel beyond the boxes of the steps in between, on the side with less in
                // the way.
                let between: Vec<&Box_> = boxes.iter().filter(|o| step_of(o) >= sa.min(sb) && step_of(o) <= sa.max(sb)).collect();
                let in_way = |after: bool| boxes.iter().filter(|o| other(o) && (step_of(o) == sa || step_of(o) == sb) && [a, b].iter().any(|end| step_of(end) == step_of(o) && if after { v0(o) >= v1(end) } else { v1(o) <= v0(end) })).count();
                let after = in_way(true) <= in_way(false);
                let v = if after { between.iter().map(|o| v1(o)).fold(f64::NEG_INFINITY, f64::max) + gap_v * 0.28 + shift } else { between.iter().map(|o| v0(o)).fold(f64::INFINITY, f64::min) - gap_v * 0.28 - shift };
                let ua = (u0(a) + u1(a)) / 2.0;
                let ub = (u0(b) + u1(b)) / 2.0;
                [xy(ua, if after { v1(a) } else { v0(a) }), xy(ua, v), xy(ub, v), xy(ub, if after { v1(b) } else { v0(b) })]
            };
            out.push_str(&polyline(pen, id, &format!("Arrow {}", i + 1), &points, &line));
            id += 1;
            middle = ((points[1].0 + points[2].0) / 2.0, (points[1].1 + points[2].1) / 2.0);
        } else {
            let flip = format!("{}{}", if x2 < x1 { " flipH=\"1\"" } else { "" }, if y2 < y1 { " flipV=\"1\"" } else { "" });
            out.push_str(&shape(
                pen,
                id,
                &format!("Arrow {}", i + 1),
                &format!("{}<a:prstGeom prst=\"straightConnector1\"><a:avLst/></a:prstGeom>{line}", at(x1.min(x2), y1.min(y2), (x2 - x1).abs(), (y2 - y1).abs(), &flip)),
                "",
                Some(&format!("<a:stCxn id=\"{}\" idx=\"{}\"/><a:endCxn id=\"{}\" idx=\"{}\"/>", a.id, site(node(a).shape, from), b.id, site(node(b).shape, to))),
            ));
            id += 1;
        }
        if let Some(label) = &e.label {
            let size = if slide { 1000.0 } else { 800.0 };
            let w = 2200000.0f64.min(len16(label) as f64 * (size / 100.0) * PT * 0.56 + 120000.0);
            let h = (size / 100.0) * PT * 1.5 + 40000.0;
            labels.push_str(&text_shape(
                pen,
                id,
                &format!("Label {}", i + 1),
                "rect",
                (middle.0 - w / 2.0, middle.1 - h / 2.0, w, h),
                &format!("<a:solidFill>{}</a:solidFill><a:ln><a:noFill/></a:ln>", clr(pen, BG, "")),
                Some(&Line { text: label, size, color: TX, bold: false }),
                "wrap=\"none\" lIns=\"36000\" tIns=\"18000\" rIns=\"36000\" bIns=\"18000\" anchor=\"ctr\"",
            ));
            id += 1;
        }
    }
    for (b, fits) in boxes.iter().zip(&fits) {
        let n = node(b);
        let (_, fill, line, text) = COLORS.iter().find(|c| c.0 == n.color).expect("a known colour");
        let geometry = SHAPES.iter().find(|s| s.0 == n.shape).expect("a known shape").1;
        out.push_str(&text_shape(
            pen,
            b.id,
            &slice16(n.text.split('\n').next().unwrap_or(""), 0, 60),
            geometry,
            (b.x, b.y, b.cx, b.cy),
            &format!("<a:solidFill>{}</a:solidFill><a:ln w=\"12700\"><a:solidFill>{}</a:solidFill></a:ln>", clr(pen, *fill, ""), match line {
                Some(line) => clr(pen, *line, ""),
                None => clr(pen, *fill, DARKER),
            }),
            Some(&Line { text: &n.text, size: common.min(*fits), color: *text, bold: false }),
            "wrap=\"square\" lIns=\"36000\" tIns=\"36000\" rIns=\"36000\" bIns=\"36000\" anchor=\"ctr\"",
        ));
    }
    out + &labels
}
