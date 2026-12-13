// Writes crates/worktrail-office/tests/vectors/ooxml.json: what upstream's writers (its built code) make of a
// set of awkward inputs. The Rust test tests/ooxml_vectors.rs makes the same from the same inputs and compares,
// part by part. Run again when upstream's src/lib/ooxml-write.ts, office-diagram.ts or picture.ts change:
//   node test_scripts/make-ooxml-vectors.mjs [path to upstream's dist]
// Nothing of upstream is changed; only its built files are read.
import { writeFileSync } from "node:fs";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";
import { deflateSync } from "node:zlib";

const here = dirname(fileURLToPath(import.meta.url));
const dist = resolve(process.argv[2] ?? join(here, "..", "..", "worktree", "dist"));
const load = (file) => import(pathToFileURL(join(dist, "src", "lib", file)).href);
const { spans, markdownBlocks, makeOffice, emptyOffice, OfficeSpecError } = await load("ooxml-write.js");
const { ZipArchive } = await load("zip.js");
const { svgSize, rasterSize, cropPngCentre } = await load("picture.js");

// The pictures a document may name: the same bytes and sizes on both sides.
const SIZES = { "wide.png": [2000, 500], "small.png": [100, 50], "tall.jpg": [300, 4000], "draw.svg": [1000, 480.5], "a&b \"c\".png": [640, 480] };
const pictures = (name) => {
  const size = SIZES[name];
  if (!size) throw new OfficeSpecError(`There is no picture "${name}".`);
  return { data: Buffer.from(`PIC:${name}`), type: name.endsWith(".jpg") ? "jpeg" : "png", width: size[0], height: size[1], ...(name.endsWith(".svg") ? { svg: Buffer.from(`<svg>${name}</svg>`) } : {}) };
};

const INLINE = [
  "plain", "", "**bold** and *italic* and `code`", "__bold__ _italic_ snake_case_name not_italic_", "a*b*c *x* * y * **", "***both***", "**a *b* c**", "*a **b** c*",
  "[link](https://example.com/a?b=1&c=2) and [**bold link**](x)", "[no link] (x) [a](b c) [](x) [a]()", "`a`` `` `b`", "**unclosed and *also", "2*3*4 and 2 * 3 * 4", "_a_b_ and _a_ b_",
  "Ελληνικά **έντονα** και *πλάγια* 😀 **😀**", "**a\nb** *c\nd*", "\\*not\\* \\_x\\_", "[a](b)[c](d)", "*a*b", "**a**b**", "__a__b__ x__y__z", "`code with **stars**` **`in bold`**", "*  spaced* *ok *", "_x_y _x_.", "****", "**  **", "* *",
  "[a\nb](c)", "tab\t*i*\t**b**", "[x](y) *[z](w)*",
];

const MARKDOWN = [
  "# Title\n\nA paragraph\nover two lines.\n\n## Second ##\n\n- one\n- two\n  - nested\n    - deeper\n      - too deep\n\n1. first\n2) second\n\ntext\n\n1. new list\n",
  "> quote\n> more\n\n> another\n>\n> gap\n\n```\ncode\n\tindented\n```\n\n~~~js\nlet a = 1;\n~~~\n\n```\n```\n\n```diagram\n{\"nodes\":[{\"id\":\"a\"}]}\n```\n\n---\n\n***\n\n_ _ _\n\n\\newpage\n\n\\pagebreak  \n",
  "| A | B | C |\n|:--|:-:|--:|\n| 1 | 2 | 3 |\n| a \\| b | **x** |\n\nafter\n\n| not a table\nnext\n\n|x|\n|-|\n",
  "![alt text](wide.png)\n\n![](<small.png>)\n\n  ![ spaced ]( tall.jpg )  \n\ntext ![inline](x.png) stays\n",
  "- item\n  continued line\n\n  not continued\n- next\n\n* star\n+ plus\n\n\t- tabbed\n10. ten\n",
  "para\n---\npara2\n\n   # indented heading\n    # too far\n#nospace\n####### seven\n# \n",
  "line one\r\nline two\rline three\n\n\u2028odd\n",
  "",
  "   \n\n  \n",
  "text\n> quote after text\ntext again\n\n- a\n> q\n- b\n",
  "```\nunclosed code\nmore",
  "# Ελληνικός *τίτλος* `κώδικας`\n\nΚείμενο με [σύνδεσμο](https://example.gr) και **έντονα**.\n",
  "|a|b|\n|--|\n|1|2|3|\n",
  "1. one\n   still one\n2. two\n\n- bullet after\n\n3. three\n",
];

const DIAGRAMS = [
  { nodes: [{ id: "a", text: "Start" }, { id: "b", text: "Check\nthe **input**", shape: "diamond", color: "yellow" }, { id: "c", text: "Store", shape: "cylinder", color: "green" }, { id: "d", text: "Done", shape: "ellipse", color: "white" }], edges: [{ from: "a", to: "b" }, { from: "b", to: "c", label: "yes" }, { from: "b", to: "d", label: "no", style: "dashed" }, { from: "c", to: "a", arrow: "both" }, { from: "a", to: "c", arrow: "none" }] },
  { direction: "down", nodes: [{ id: "a" }, { id: "b" }, { id: "c" }, { id: "d" }, { id: "e" }], edges: [{ from: "a", to: "b" }, { from: "a", to: "c" }, { from: "b", to: "d" }, { from: "c", to: "d" }, { from: "d", to: "e" }, { from: "e", to: "a", label: "again and again" }, { from: "a", to: "e" }] },
  { lanes: ["Customer", "Bank"], nodes: [{ id: "1", text: "Asks", lane: "Customer" }, { id: "2", text: "Reads the request carefully", lane: "Bank", shape: "box" }, { id: "3", text: "Answers", lane: "Bank", color: "orange" }, { id: "4", text: "Gets it", lane: "Customer", color: "light" }, { id: "5", text: "Files", lane: "Back office", color: "gray" }], edges: [{ from: "1", to: "2" }, { from: "2", to: "3" }, { from: "3", to: "4" }, { from: "3", to: "5" }, { from: "1", to: "4" }] },
  { direction: "down", lanes: ["A", "B"], nodes: [{ id: "x", lane: "A" }, { id: "y", lane: "B" }, { id: "z", lane: "A" }], edges: [{ from: "x", to: "y" }, { from: "y", to: "z" }, { from: "x", to: "z" }] },
  { layers: ["Channels", "Services", "Data"], nodes: [{ id: "web", layer: "Channels" }, { id: "app", layer: "Channels" }, { id: "api", text: "API gateway", layer: "Services", color: "lightblue" }, { id: "db", layer: "Data", shape: "cylinder" }, { id: "dw", layer: "Data", shape: "cylinder" }], edges: [{ from: "web", to: "api" }, { from: "app", to: "api" }, { from: "api", to: "db" }, { from: "api", to: "dw" }, { from: "web", to: "db" }] },
  { direction: "down", layers: ["Top", "Bottom"], nodes: [{ id: "t", layer: "Top" }, { id: "b1", layer: "Bottom" }, { id: "b2", layer: "Bottom" }], edges: [{ from: "t", to: "b1" }, { from: "b1", to: "b2" }, { from: "b2", to: "b1" }] },
  { nodes: [{ id: "a", col: 1, row: 1 }, { id: "b", col: 3, row: 1 }, { id: "c", col: 2, row: 1 }, { id: "d", col: 2, row: 3 }, { id: "e", col: 1.0, row: 2 }], edges: [{ from: "a", to: "b", label: "over c" }, { from: "c", to: "d" }, { from: "d", to: "c" }, { from: "a", to: "e" }, { from: "e", to: "d" }, { from: "b", to: "a" }] },
  { direction: "down", nodes: [{ id: "a", col: 1, row: 1 }, { id: "b", col: 1, row: 3 }, { id: "c", col: 1, row: 2 }, { id: "d", col: 2, row: 2 }], edges: [{ from: "a", to: "b" }, { from: "a", to: "d" }, { from: "d", to: "b" }, { from: "b", to: "a" }] },
  { nodes: [{ id: "solo", text: "One box with a rather long text that has to wrap over several lines to fit at all, Ελληνικά 😀" }] },
  { nodes: Array.from({ length: 12 }, (_, i) => ({ id: `n${i}`, text: `Step ${i} *of* **twelve**` })), edges: Array.from({ length: 11 }, (_, i) => ({ from: `n${i}`, to: `n${i + 1}` })).concat([{ from: "n0", to: "n5" }, { from: "n11", to: "n2", label: "back" }, { from: "n3", to: "n9" }, { from: "n4", to: "n8" }, { from: "n6", to: "n1" }]) },
  { nodes: [{ id: "a" }, { id: "b" }, { id: "c" }, { id: "d" }], edges: [{ from: "a", to: "b" }, { from: "a", to: "c" }, { from: "a", to: "d" }, { from: "b", to: "c" }, { from: "c", to: "b" }, { from: "b", to: "d" }, { from: "d", to: "b" }] },
];

const BAD_DIAGRAMS = [
  [], { nodes: [] }, { nodes: [{}] }, { nodes: [{ id: "a" }, { id: "a" }] }, { nodes: [{ id: "a", text: 5 }] }, { nodes: [{ id: "a", lane: 3 }] }, { nodes: [{ id: "a", col: 0, row: 1 }] }, { nodes: [{ id: "a", col: 1.5, row: 1 }] },
  { nodes: [{ id: "a", col: 1 }] }, { nodes: [{ id: "a", col: 1, row: 1 }, { id: "b" }] }, { nodes: [{ id: "a", col: 1, row: 1 }, { id: "b", col: 1, row: 1 }] }, { nodes: [{ id: "a", shape: "star" }] }, { nodes: [{ id: "a", color: "red" }] },
  { nodes: [{ id: "a" }], edges: 5 }, { nodes: [{ id: "a" }], edges: [{ from: "a", to: "zz" }] }, { nodes: [{ id: "a" }], edges: [{ from: 3, to: "a" }] }, { nodes: [{ id: "a" }], edges: [{ from: "a", to: "a" }] }, { nodes: [{ id: "a" }, { id: "b" }], edges: [{ from: "a", to: "b", label: 5 }] },
  { nodes: [{ id: "a" }, { id: "b" }], edges: [{ from: "a", to: "b", style: "dotted" }] }, { nodes: [{ id: "a" }, { id: "b" }], edges: [{ from: "a", to: "b", arrow: "start" }] }, { direction: "left", nodes: [{ id: "a" }] }, { lanes: "x", nodes: [{ id: "a" }] },
  { lanes: ["x"], nodes: [{ id: "a" }] }, { nodes: [{ id: "a", lane: "x" }, { id: "b" }] }, { lanes: ["x"], nodes: [{ id: "a", lane: "x", col: 1, row: 1 }] }, { nodes: [{ id: "a", lane: "x", layer: "y" }] }, { nodes: Array.from({ length: 31 }, (_, i) => ({ id: `n${i}` })) },
  { nodes: [{ id: "a" }, "b"] }, { nodes: [{ id: "a" }], edges: ["x"] },
];

const J = JSON.stringify;
const FILES = [
  ...MARKDOWN.map((source) => ["docx", source, "The title"]),
  ["docx", "No heading here, just [a link](https://example.com/?a=1&b=<2>) and [another](https://example.com/2).", "Title & <more>"],
  ["docx", "![a&b \"c\"](a&b \"c\".png)\n\n![again](a&b \"c\".png)\n\n![drawing](draw.svg)\n\n![tall](tall.jpg)\n\n![small](small.png)\n", "Pictures"],
  ["docx", "![missing](nope.png)", "x"],
  ...DIAGRAMS.map((d, i) => ["docx", `# Diagram ${i}\n\n\`\`\`diagram\n${J(d)}\n\`\`\`\n\ntext\n\n\`\`\` Diagram \n${J(DIAGRAMS[0])}\n\`\`\`\n`, "Diagrams"]),
  ...BAD_DIAGRAMS.map((d) => ["docx", `\`\`\`diagram\n${J(d)}\n\`\`\`\n`, "Bad"]),
  ["docx", "control \u0001\u000b chars \ufffe and <tags> & \"quotes\" 'single'\n", "Ctl"],
  ["xlsx", J({ sheets: [{ name: "Data", header: true, rows: [["Name", "Amount", "Day", true, 5, null, "=A1"], ["Άννα", 12.5, "2026-11-02", false, -0, "", "=SUM(B2:B3)"], ["multi\nline text here", 1e21, "1900-02-28", true, 1e-7, "x", "="], ["long ".repeat(30), 123456789012345678901234567890, "2026-13-45", null, 0.1, "0099-01-01", "=A&\"<x>\""], ["😀😀", 2.5e-10, "0000-00-00", null, 100, "1900-03-01", "= 1"]] }, { name: "Empty", rows: [] }, { name: "Widths", widths: [5, 12.5, 100], rows: [["a", "b", "c", "d"], [], [null, null]] }] }), "Book"],
  ["xlsx", J({ sheets: [{ name: "One", rows: [[1]] }] }), "One"],
  ["xlsx", J({ sheets: [{ name: "H", header: true, rows: [] }, { name: "ΕΛΛΗΝΙΚΑ", header: false, rows: [["2026-02-29", "2026-02-30", "1899-12-31", "1900-01-01", "9999-12-31", "2026-11-02 ", " 2026-11-02"]] }] }), "Dates"],
  ...[{}, [], { sheets: [] }, { sheets: [5] }, { sheets: [{}] }, { sheets: [{ name: " " }] }, { sheets: [{ name: "a".repeat(32), rows: [] }] }, { sheets: [{ name: "a/b", rows: [] }] }, { sheets: [{ name: "'a", rows: [] }] },
    { sheets: [{ name: "A", rows: [] }, { name: "a", rows: [] }] }, { sheets: [{ name: "A" }] }, { sheets: [{ name: "A", rows: [5] }] }, { sheets: [{ name: "A", rows: [[1, [2]]] }] }, { sheets: [{ name: "A", rows: [[{}]] }] },
    { sheets: [{ name: "A", rows: [], widths: 5 }] }, { sheets: [{ name: "A", rows: [], widths: [0] }] }, { sheets: [{ name: "A", rows: [], widths: ["5"] }] }, { sheets: [{ name: "A", rows: [], widths: null }] }, { sheets: [{ name: "A", rows: [], header: "yes" }] }, { sheets: [{ name: "A", rows: [], header: null }] },
    { sheets: [{ name: "😀".repeat(16), rows: [] }] }, { sheets: [{ name: "😀".repeat(15), rows: [[1]] }] }, "text", 5, null].map((s) => ["xlsx", J(s), "Bad"]),
  ["pptx", J({ slides: [{ layout: "title", title: "The **deck**", subtitle: "Line one\nLine two" }, { title: "Bullets", bullets: ["plain", "  - nested *italic*", "\t\t• deep `code`", "      too deep", "* star [link](https://example.com)", ""], notes: "Speaker notes\nsecond line" }, { title: "", bullets: [] }, { title: "No notes", notes: "" }, { title: "Null things", subtitle: null, notes: null, image: null, diagram: null, layout: null, bullets: null }] }), "Deck"],
  ["pptx", J({ slides: [{ title: "", bullets: ["x"] }] }), "Fallback title"],
  ["pptx", J({ slides: [{ title: "Picture", image: "wide.png" }, { title: "Picture and text", image: "tall.jpg", bullets: ["one", "two"] }, { title: "Same again", image: "wide.png", notes: "n" }, { title: "Drawing", image: "draw.svg" }, { title: "Empty image", image: "" }] }), "Pictures"],
  ["pptx", J({ slides: [{ title: "x", image: "nope.png" }] }), "x"],
  ...DIAGRAMS.map((d, i) => ["pptx", J({ slides: [{ title: `Diagram ${i}`, diagram: d }, { title: "With text", bullets: ["left", "third"], diagram: d, notes: i % 2 ? "notes" : undefined }] }), "Diagrams"]),
  ...BAD_DIAGRAMS.map((d) => ["pptx", J({ slides: [{ title: "Bad", diagram: d }] }), "Bad"]),
  ...[{}, { slides: [] }, { slides: ["x"] }, { slides: [{}] }, { slides: [{ title: 5 }] }, { slides: [{ title: "a", layout: "big" }] }, { slides: [{ title: "a", subtitle: 5 }] }, { slides: [{ title: "a", notes: [] }] }, { slides: [{ title: "a", image: 5 }] },
    { slides: [{ title: "a", bullets: "x" }] }, { slides: [{ title: "a", bullets: [1] }] }, { slides: [{ title: "a", layout: "title", diagram: DIAGRAMS[0] }] }, { slides: [{ title: "a", layout: "title", image: "wide.png" }] }, { slides: [{ title: "a", image: "wide.png", diagram: DIAGRAMS[0] }] }, [], "x"].map((s) => ["pptx", J(s), "Bad"]),
];

// Numbers spelled as a person or another program writes them, not as JSON.stringify does: the reader of each
// program turns the text into a double, and the cell holds what the double is written as.
const NUMBERS = ["1.0", "1e5", "1E+2", "-0", "-0.0", "0.1e1", "12345678901234567890", "123456789012345678901234567890", "1.2345678901234567e-7", "2.2250738585072011e-308", "9.87654321987654e+25", "0.30000000000000004", "5e-324", "1.7976931348623157e308", "4.35", "0.000001", "0.0000001", "1e21", "1e-7", "123456789.12345678", "9007199254740993", "0.1", "2.5e-10", "100", "1.5E3", "8.41e21", "5.0e-1", "1.00000000000000011102230246251565404236316680908203125", "72057594037927945", "0.6822871999174", "3.141592653589793238462643383279", "-1.7976931348623157E+308", "6.02214076e23", "1e-323", "4.9406564584124654e-324"];
FILES.push(["xlsx", `{"sheets":[{"name":"Numbers","widths":[12.50, 1e1, 7.0],"rows":[${NUMBERS.map((n) => `[${n}, "${n}"]`).join(",")}]}]}`, "Numbers"]);
FILES.push(["xlsx", `{"sheets":[{"name":"Too large","rows":[[1e400]]}]}`, "Refused by both, in other words"]);
FILES.push(["pptx", `{"slides":[{"title":"Placed","diagram":{"nodes":[{"id":"a","col":1.0,"row":1e0},{"id":"b","col":2.0,"row":1},{"id":"c","col":2,"row":2.0}],"edges":[{"from":"a","to":"b"},{"from":"a","to":"c"}]}}]}`, "Placed"]);

// Texts and diagrams by the thousand, from a seed, for what was ported by hand: the inline scanner (upstream's
// pattern looks behind and ahead), the cutting into blocks, and the layout of a diagram.
let seed = 20261212;
const random = () => {
  seed = (Math.imul(seed, 1664525) + 1013904223) >>> 0;
  return seed / 4294967296;
};
const pick = (list) => list[Math.floor(random() * list.length)];
const text = (alphabet, longest) => Array.from({ length: 1 + Math.floor(random() * longest) }, () => pick(alphabet)).join("");
const INLINE_MARKS = ["*", "*", "_", "_", "`", "[", "]", "(", ")", "\\", "a", "b", " ", " ", "**", "__", "é", "1", "\n", "😀", "\t", "x_y", "](", "\u00a0"];
const RANDOM_INLINE = Array.from({ length: 4000 }, () => text(INLINE_MARKS, 14));
const BLOCK_MARKS = ["#", "# ", "- ", "* ", "1. ", "2) ", "> ", ">", "|", " | ", "|-|", "---", "***", "_ _ _", "```", "~~~", "\\newpage", "![a](b.png)", "\n", "\n", "\n\n", "  ", "    ", "\t", "a", "word ", ":-:", "\\|", "\r\n", "diagram", "+ ", "10. ", "-", "*", "_", " "];
const RANDOM_BLOCKS = Array.from({ length: 2500 }, () => text(BLOCK_MARKS, 16));
const randomDiagram = () => {
  const count = 1 + Math.floor(random() * 9);
  const mode = pick(["free", "free", "lanes", "layers", "placed"]);
  const bands = ["One", "Two", "Three"].slice(0, 1 + Math.floor(random() * 3));
  const places = Array.from({ length: 16 }, (_, i) => [1 + (i % 4), 1 + Math.floor(i / 4)]).sort(() => random() - 0.5);
  const nodes = Array.from({ length: count }, (_, i) => ({
    id: `n${i}`,
    ...(random() < 0.6 ? { text: text(["word ", "long-word-here ", "**b** ", "\n", "Ελληνικά ", "x"], 6) } : {}),
    ...(random() < 0.5 ? { shape: pick(["box", "round", "ellipse", "diamond", "cylinder"]) } : {}),
    ...(random() < 0.5 ? { color: pick(["blue", "orange", "gray", "yellow", "lightblue", "green", "light", "white"]) } : {}),
    ...(mode === "lanes" ? { lane: pick(bands) } : {}),
    ...(mode === "layers" ? { layer: pick(bands) } : {}),
    ...(mode === "placed" ? { col: places[i][0], row: places[i][1] } : {}),
  }));
  const edges = [];
  for (let k = Math.floor(random() * count * 1.6); k > 0; k--) {
    const [from, to] = [pick(nodes).id, pick(nodes).id];
    if (from !== to) edges.push({ from, to, ...(random() < 0.3 ? { label: text(["yes", "no ", "a label "], 2) } : {}), ...(random() < 0.2 ? { style: "dashed" } : {}), ...(random() < 0.3 ? { arrow: pick(["end", "both", "none"]) } : {}) });
  }
  return { ...(random() < 0.5 ? { direction: pick(["right", "down"]) } : {}), nodes, edges };
};
const RANDOM_DIAGRAMS = Array.from({ length: 400 }, randomDiagram);
// What a diagram becomes on a slide and in a Word document: the two parts that hold it, as a sum of their text
// (the whole would be many megabytes).
const sum = (text) => {
  let h = 0x811c9dc5;
  for (const byte of Buffer.from(text, "utf8")) h = Math.imul(h ^ byte, 0x01000193) >>> 0;
  return h;
};
// A value as text with the keys of every object in one order, so that the order they were set in does not count.
const ordered = (value) => JSON.stringify(value, (_, v) => (v && typeof v === "object" && !Array.isArray(v) ? Object.fromEntries(Object.entries(v).sort(([a], [b]) => (a < b ? -1 : 1))) : v));
const drawn = (diagram, bullets) => {
  try {
    const slide = new ZipArchive(makeOffice("pptx", J({ slides: [{ title: "D", bullets: bullets ? ["text"] : [], diagram }] }), "D", pictures)).text("ppt/slides/slide1.xml");
    const word = new ZipArchive(makeOffice("docx", "```diagram\n" + J(diagram) + "\n```\n", "D", pictures)).text("word/document.xml");
    return { slide: [slide.length, sum(slide)], word: [word.length, sum(word)] };
  } catch (error) {
    if (error instanceof OfficeSpecError) return { error: error.message };
    throw error;
  }
};

const scrub = (text) => text.replace(/>\d{4}-\d\d-\d\dT\d\d:\d\d:\d\dZ</g, ">NOW<");
const partsOf = (buffer) => {
  const zip = new ZipArchive(buffer);
  return zip.names().map((name) => (/\.(xml|rels)$/.test(name) ? [name, scrub(zip.text(name))] : [name, { hex: zip.read(name).toString("hex") }]));
};
const made = (make) => {
  try {
    return { parts: partsOf(make()) };
  } catch (error) {
    if (error instanceof OfficeSpecError) return { error: error.message };
    throw error;
  }
};

// Pictures: sizes of SVG texts and of PNG / JPEG bytes, and the middle of a PNG.
const png = (w, h, colour, filters, phys) => {
  const channels = { 0: 1, 2: 3, 4: 2, 6: 4 }[colour];
  const raw = Buffer.alloc(h * (w * channels + 1));
  for (let y = 0; y < h; y++) {
    raw[y * (w * channels + 1)] = filters[y % filters.length];
    for (let x = 0; x < w * channels; x++) raw[y * (w * channels + 1) + 1 + x] = (x * 7 + y * 13 + x * y) & 0xff;
  }
  const chunk = (type, body) => { const out = Buffer.alloc(12 + body.length); out.writeUInt32BE(body.length, 0); out.write(type, 4, "latin1"); body.copy(out, 8); return out; };
  const head = Buffer.alloc(13); head.writeUInt32BE(w, 0); head.writeUInt32BE(h, 4); head[8] = 8; head[9] = colour;
  const physBody = Buffer.alloc(9); if (phys) { physBody.writeUInt32BE(phys, 0); physBody.writeUInt32BE(phys, 4); physBody[8] = 1; }
  return Buffer.concat([Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]), chunk("IHDR", head), ...(phys ? [chunk("pHYs", physBody)] : []), chunk("IDAT", deflateSync(raw)), chunk("IEND", Buffer.alloc(0))]);
};
const pixels = async (data) => {
  // The pixels of a PNG this script or upstream made, unfiltered: cropping by more than it has gives them back whole.
  const { inflateSync } = await import("node:zlib");
  const chunks = [];
  for (let p = 8; p + 8 <= data.length;) { const length = data.readUInt32BE(p); chunks.push([data.toString("latin1", p + 4, p + 8), data.subarray(p + 8, p + 8 + length)]); p += 12 + length; }
  const head = chunks.find((c) => c[0] === "IHDR")[1];
  return { width: head.readUInt32BE(0), height: head.readUInt32BE(4), raw: inflateSync(Buffer.concat(chunks.filter((c) => c[0] === "IDAT").map((c) => c[1]))).toString("hex") };
};
const SVGS = [
  '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1000 480"></svg>', '<svg width="12cm" height="80mm"/>', "<svg width='300' viewBox='0,0 600,200'>", '<svg height="2in" viewBox=" 0 0 300 100 ">', '<svg width="100%" height="50%" viewBox="0 0 10 20">',
  '<svg width="100%">', "<p>none</p>", '<?xml version="1.0"?>\n<SVG WIDTH="10pt" HEIGHT="2pc">', '<svg width="1.2.3" height="5" viewBox="0 0 0 5">', '<svg data-width="9" width = "7.5px" height= "3">', '<svg viewBox="0 0 1e2 50">', '<svg viewBox="0 0 100">', '<svg width=".5" height="5.">',
];
const RASTERS = [png(40, 30, 6, [0, 1, 2, 3, 4]), png(33, 17, 2, [4, 3, 1], 7559), png(8, 8, 0, [0]), png(21, 20, 4, [2, 4], 3780), Buffer.from("ffd8ffe000104a46494600010100000100010000ffdb0043" + "00".repeat(67) + "ffc0000b080123045601011100", "hex"), Buffer.from("ffd8ffe10004aabbffc200110800100020030111000211010311010000", "hex"), Buffer.from("GIF89a"), Buffer.from("ffd8ff", "hex"), Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a])];
const tried = (run) => { try { return run(); } catch (error) { return { error: error.message }; } };
const crops = [];
for (const [at, w, h] of [[0, 20, 10], [0, 40, 30], [0, 39.5, 0.2], [1, 11, 17], [1, 5.5, 5.4], [2, 3, 3], [3, 10, 9], [0, 100, 5]]) {
  crops.push({ picture: at, width: w, height: h, ...(await pixels(cropPngCentre(RASTERS[at], w, h))) });
}

const out = {
  spans: INLINE.map((text) => ({ in: text, out: spans(text) })),
  blocks: MARKDOWN.map((text) => ({ in: text, out: markdownBlocks(text) })),
  files: FILES.map(([format, source, title]) => ({ format, source, title, ...made(() => makeOffice(format, source, title, pictures)) })),
  empty: ["docx", "xlsx", "pptx"].map((format) => ({ format, ...made(() => emptyOffice(format, "Empty one")) })),
  randomSpans: RANDOM_INLINE.map((text) => [text, sum(ordered(spans(text)))]),
  randomBlocks: RANDOM_BLOCKS.map((text) => [text, sum(ordered(markdownBlocks(text)))]),
  randomDiagrams: RANDOM_DIAGRAMS.map((diagram, i) => ({ diagram, bullets: i % 2 === 0, ...drawn(diagram, i % 2 === 0) })),
  svgs: SVGS.map((text) => ({ in: text, out: tried(() => svgSize(text)) })),
  rasters: RASTERS.map((data) => ({ hex: data.toString("hex"), out: tried(() => rasterSize(data)) })),
  crops,
};
const file = join(here, "..", "crates", "worktrail-office", "tests", "vectors", "ooxml.json");
writeFileSync(file, JSON.stringify(out));
console.log(`random: ${out.randomSpans.length} texts, ${out.randomBlocks.length} documents, ${out.randomDiagrams.length} diagrams (${out.randomDiagrams.filter((d) => d.error).length} refused)`);
console.log(`${file}: ${out.spans.length} texts, ${out.blocks.length} documents, ${out.files.length} files (${out.files.filter((f) => f.error).length} refused), ${out.svgs.length + out.rasters.length + out.crops.length} pictures`);
