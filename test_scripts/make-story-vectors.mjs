#!/usr/bin/env node
// Vectors for the parts of workstreams and of the story that must be upstream's to the letter, made by upstream's
// built code (../worktree/dist) from seeded inputs:
//
//   lineage   the versions of a node's files (ids, labels, links with their ratios, page changes)
//   labels    the version ending of a name
//   links     the address of a saved email in Outlook on the web
//   html      a chapter's text as the page of the story writes it (days and times in the zone Europe/Athens)
//
// Writes crates/worktrail-core/tests/vectors/story.json, read by tests/story_vectors.rs. Upstream is only run.
// Run it again when upstream's lineage.ts, storyPage.ts or emailWebLink change:  node test_scripts/make-story-vectors.mjs
import { writeFileSync } from "node:fs";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";

process.env.TZ = "Europe/Athens";
const here = dirname(fileURLToPath(import.meta.url));
const dist = resolve(here, "..", "..", "worktree", "dist", "src");
const { lineage, versionLabel } = await import(pathToFileURL(join(dist, "lineage.js")).href);
const { emailWebLink } = await import(pathToFileURL(join(dist, "emails.js")).href);
const { storyHtml } = await import(pathToFileURL(join(dist, "storyPage.js")).href);

let seed = 20261212;
const rnd = () => {
  seed = (Math.imul(seed, 1664525) + 1013904223) >>> 0;
  return seed / 4294967296;
};
const int = (n) => Math.floor(rnd() * n);
const pick = (list) => list[int(list.length)];

const WORDS = ["budget", "Budget", "plan", "review", "the", "of", "and", "risk", "ΣΧΕΔΙΟ", "σχέδιο", "Προϋπολογισμός", "ΟΔΟΣ", "οδός", "λόγος", "ΛΟΓΟΣ", "straße", "İstanbul", "naïve", "2026", "12.5%", "Q3", "page", "3", "€1,200", "data-driven", "re:", "—", "😀", "ﬁnance", "DŽ", "ǅ", "ß", "ΐ", "total", "cost", "team", "scope", "timeline", "vendor", "contract", "clause", "payment", "delivery", "milestone", "owner", "status", "next", "steps", "open", "items"];
const sentence = (n) => Array.from({ length: n }, () => pick(WORDS)).join(pick([" ", " ", " ", "  ", "\n", "\t", ", "]));
const page = () => sentence(pick([3, 12, 40, 60, 90, 140]));
const BASES = ["Budget Plan", "Steering Deck", "ΣΧΕΔΙΟ Προϋπολογισμού", "Vendor Contract", "report", "Q3 Review of the Plan", "Notes", "Σημειώσεις Έργου"];
const ENDS = ["", "", " v2", " v3", "_v1.2", " - v final", " vpreread", " v2 wip", " V4 font fixes", " draft", " final", " (1)", " copy", " 2026-03-05", " 05.03.2026", "_20260305", " v 3", "-vΤελικό", " updated", " revised", " v10", " shared", " proposal"];
const EXTS = [".pdf", ".pptx", ".docx", ".PDF", ".xlsx", ".txt", ""];
const iso = () => new Date(Date.UTC(2026, int(12), 1 + int(28), int(24), int(60), int(60))).toISOString();

function sightings() {
  const out = [];
  const families = 1 + int(3);
  for (let f = 0; f < families; f++) {
    const base = pick(BASES);
    let pages = Array.from({ length: 1 + int(6) }, page);
    const steps = 1 + int(5);
    for (let s = 0; s < steps; s++) {
      // The next version: some pages kept, some changed, some added or dropped.
      pages = pages.flatMap((p) => {
        const r = rnd();
        if (r < 0.55) return [p];
        if (r < 0.8) return [`${p} ${sentence(1 + int(6))}`];
        if (r < 0.9) return [];
        return [p, page()];
      });
      if (pages.length === 0) pages = [page()];
      const name = `${rnd() < 0.8 ? base : pick(BASES)}${pick(ENDS)}`;
      const copies = 1 + int(3);
      for (let c = 0; c < copies; c++) {
        const ext = pick(EXTS);
        const unread = rnd() < 0.15;
        const same = c > 0 && rnd() < 0.5;
        out.push({
          file: `/tree/node/_emails/e${out.length}/attachments/${name}${ext}`,
          name: `${name}${ext}`,
          size: unread && rnd() < 0.5 ? 1000 + int(5) : 1000 + int(900000),
          at: iso(),
          email: `k${int(12)}`,
          pages: unread ? null : same ? [...pages] : rnd() < 0.2 ? pages.map((p) => p.toUpperCase()) : rnd() < 0.2 ? [] : [...pages],
        });
      }
    }
  }
  // Some in another order than time.
  return rnd() < 0.5 ? out.sort(() => rnd() - 0.5) : out;
}

const cases = Array.from({ length: 90 }, sightings);
cases.push([], [{ file: "/a/x.pdf", name: "x.pdf", size: 0, at: "2026-01-01T00:00:00.000Z", email: "k", pages: [""] }]);
const names = [...new Set([...BASES.flatMap((b) => ENDS.flatMap((e) => EXTS.map((x) => `${b}${e}${x}`))), "v2", "plan v", "plan  v2.pdf", "plan_v2_wip_font fixes.pptx", "plan v2 (2).pdf", "Plan V.3", "plan-v-3", "x.tar.gz", "ΣΧΕΔΙΟ V2 WIP.PDF", "plan v2.final.pdf", ""])];

const id = "AAMkAGI2-abc_def-XYZ_123=";
const LINKS = [
  "https://outlook.office365.com/owa/?ItemID=AAMkOLD%2Bxx%2Fyy%3D&exvsurl=1&viewmodel=ReadMessageItem",
  "https://outlook.office365.com/owa/?exvsurl=1&ItemID=old&viewmodel=ReadMessageItem#frag ment",
  "https://outlook.office365.com/owa/?ItemID=a&ItemID=b&x=1",
  "https://outlook.office365.com/owa/?itemid=a&x=y z&q=α+β&e=%41%zz&plus=a+b&tilde=~&star=*&quote='\"<>",
  "https://outlook.office365.com/owa/",
  "https://outlook.office365.com/owa/?",
  "https://outlook.office365.com/owa/?x=1&&y&=z&ItemID",
  "https://outlook.office365.com/mail/deeplink/read/AAMk%2Fx?ItemID=q",
  "https://outlook.office365.com:443/owa/../x/./y?ItemID=1",
  "HTTPS://Outlook.Office365.COM/owa/?ItemID=1",
  "https://user:pass@outlook.office365.com/owa/?ItemID=1",
  "https://outlook.office365.com/οwa/φάκελος?ItemID=1&κ=λ",
  "https://ουτλοοκ.example/owa/?ItemID=1",
  "https://outlook.office365.com/owa/ path/?ItemID=1",
  "http://outlook.office365.com/owa/?ItemID=1",
  "ftp://outlook.office365.com/owa/?ItemID=1",
  "javascript:alert(1)",
  "data:text/html,<b>x</b>",
  "outlook.office365.com/owa/?ItemID=1",
  "//outlook.office365.com/owa/?ItemID=1",
  "https:outlook.office365.com/owa?ItemID=1",
  "https://",
  " https://outlook.office365.com/owa/?ItemID=1 ",
  "https://outlook.office365.com/owa/?ItemID=1\n",
  "https://[::1]/owa/?ItemID=1",
  "https://outlook.office365.com\\owa\\?ItemID=1",
  "",
];
const links = [];
for (const webLink of LINKS) for (const messageId of [id, "", undefined, "plain"]) {
  const email = { key: "k", webLink, ...(messageId === undefined ? {} : { messageId }) };
  links.push([email, emailWebLink(email)]);
}
links.push([{ key: "k" }, emailWebLink({ key: "k" })], [{ key: "k", webLink: null, messageId: id }, emailWebLink({ key: "k", webLink: null, messageId: id })]);

const ref = (kind, key, more = {}) => ({ ref: `${kind}:${key}`, kind, title: `Title <${key}> & "co"`, date: null, from: null, email: null, file: null, version: null, line: null, missing: false, document: null, archived: null, documentArchived: null, hidden: null, ...more });
const REFS = [
  ref("email", "k1", { email: "k1", from: "Άννα <a@b.gr>", date: "2026-09-05T07:04:00.000Z" }),
  ref("email", "k2", { email: "k2", date: "2026-01-31T22:30:00Z", hidden: true }),
  ref("email", "gone", { missing: true }),
  ref("file", "k1/Plan v2.pdf", { email: "k1", file: "/tree/n/_emails/k1/attachments/Plan v2.pdf", version: "abcdef012345", date: "2026-03-29T01:30:00.000Z", document: true, archived: false, documentArchived: null, hidden: false }),
  ref("file", "k2/x'y\".docx", { email: "k2", file: "/tree/n/x'y\".docx", document: false, archived: true }),
  ref("version", "abcdef012345", { version: "abcdef012345", file: "/tree/n/Plan v2.pdf", date: "2026-10-25T00:30:00.000Z", hidden: true }),
  ref("version", "000000000000", { version: "000000000000", date: "2026-06-15" }),
  ref("doc", "Notes.md", { file: "/tree/n/_documents/Notes.md", date: "not a date", documentArchived: true }),
  ...["2026-02-10T10:00:00Z", "2026-04-10T10:00:00+03:00", "2026-05-10T23:59:59.999Z", "2026-07-01T00:00:00Z", "2026-08-15T12:00:00Z", "2026-11-30T21:59:00Z", "2026-12-31T22:00:00Z"].map((date, n) => ref("email", `m${n}`, { email: `m${n}`, date })),
];
const TEXTS = [
  "Plain paragraph\nthat goes on.\n\nSecond one with **bold**, *italic*, _also_ and `code <b>`.",
  "# Heading [[email:k1]]\n## Two\n##### five marks\n#nospace",
  "- one [[email:k1|the first mail]]\n- two\n  goes on\n* three\n• four\n1. first\n2) second\ntext after a list\n\nafter",
  "> quoted [[file:k1/Plan v2.pdf]]\n>bare\n> ",
  "<script>alert(1)</script> <img src=x onerror=alert(1)> <a href=\"https://evil.example\">x</a> & ' \"",
  "[a link](https://evil.example) ![a picture](https://evil.example/p.png) [[email:k1|<b>bold</b>]] [[email:unknown|words]] [[email:unknown]]",
  "**[[email:k1]]** *[[file:k1/Plan v2.pdf|plan]]* __[[version:abcdef012345]]__ _[[doc:Notes.md]]_ ***[[email:k2]]*** *[[email:k1]]_",
  "[[email: k1 ]] [[email:k1|]] [[email:k1|  ]] [[EMAIL:k1]] [[email:k1]] [[email:gone]] [[file:k2/x'y\".docx]] [[version:000000000000|v0]] [[doc:Notes.md|the notes]]",
  "a*b*c *a b* * not* *not * **a*b** _a_b_ snake_case_word _x_ 2*3*4 (*x*) *x*y",
  "`a` `` `b ``` **a** ** b ** **a**b** ****",
  "line one\r\nline two\r\n\r\n- item\r\n",
  "  indented\n\t- tabbed item\n   1. spaced\n-no space\n1.no space\n10. ten\n- \n-  two spaces",
  "trailing spaces   \n \nnon-breaking above\n separator in a line here",
  "Ελληνικά: **έντονα** και *πλάγια* [[email:k1|το μήνυμα]] — τέλος.",
  "[[email:m0]] [[email:m1]] [[email:m2]] [[email:m3]] [[email:m4]] [[email:m5]] [[email:m6]]",
  "",
  "\n\n\n",
  "[[email:k1]][[email:k2]]\n[[email:k1|a|b]] [[email:k1]]] [[[email:k1]] [[email:]] [[email:|x]]",
  "&amp; &lt; already escaped; $1 $& dollars; back\\slash",
  "> - quote with a mark\n- > item with a mark\n# - heading\n- # item",
];
const html = TEXTS.map((text) => [text, storyHtml(text, REFS)]);
html.push(["two of one name: [[email:k1]]", storyHtml("two of one name: [[email:k1]]", [REFS[0], { ...REFS[0], title: "The later one" }])]);

const out = {
  lineage: cases.map((given) => [given, lineage(given)]),
  labels: names.map((name) => [name, versionLabel(name)]),
  links,
  references: REFS,
  html,
};
const file = join(here, "..", "crates", "worktrail-core", "tests", "vectors", "story.json");
writeFileSync(file, `${JSON.stringify(out)}\n`);
console.log(`${out.lineage.length} lineages (${out.lineage.reduce((n, [, v]) => n + v.length, 0)} versions), ${out.labels.length} labels, ${out.links.length} links, ${out.html.length} texts -> ${file}`);
