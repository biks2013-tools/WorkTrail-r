#!/usr/bin/env node
// The fixed parts of the two HTML pages (`workstream page`, `story page`) and the script that draws covers, taken
// from upstream as it is built (../worktree/dist), so that nothing of them is typed again:
//
//   crates/worktrail-core/src/pages/workstreams.css, workstreams.body.html, workstreams.js
//   crates/worktrail-core/src/pages/story.css, story.js
//   crates/worktrail-platform/src/covers.jxa
//
// The pages' parts are cut out of the pages upstream writes for an empty node (in temporary folders: a root, a
// home); the covers script is read from upstream's built module. Upstream is run and read, never changed.
// Run it again when upstream's pages change:  node test_scripts/extract-page-templates.mjs
import { spawnSync } from "node:child_process";
import { mkdtempSync, mkdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const here = dirname(fileURLToPath(import.meta.url));
const upstream = resolve(here, "..", "..", "worktree");
const main = join(upstream, "dist", "src", "main.js");
const base = mkdtempSync(join(tmpdir(), "worktrail-templates-"));
const env = { PATH: process.env.PATH ?? "", HOME: join(base, "home"), WORKTREE_ROOT: join(base, "root"), WORKTREE_MEETINGS_DIR: join(base, "meetings") };
for (const dir of [env.HOME, env.WORKTREE_MEETINGS_DIR]) mkdirSync(dir, { recursive: true });
const run = (...args) => {
  const done = spawnSync(process.execPath, [main, ...args], { env, cwd: env.HOME, encoding: "utf8" });
  if (done.status !== 0) throw new Error(`upstream ${args.join(" ")}: ${done.stderr}`);
  return JSON.parse(done.stdout);
};
const between = (text, start, end, what) => {
  const from = text.indexOf(start);
  const to = text.indexOf(end, from + start.length);
  if (from < 0 || to < 0) throw new Error(`upstream's page no longer has ${what}: this script needs a look.`);
  return text.slice(from + start.length, to);
};
run("init");
run("node", "add", "/", "Empty", "--kind", "project");
const streams = readFileSync(run("workstream", "page", "Empty").file, "utf8");
const story = readFileSync(run("story", "page", "Empty").file, "utf8");
const lastScript = (text) => text.slice(text.lastIndexOf("<script>") + 8, text.lastIndexOf("</script></body></html>"));
const pages = join(here, "..", "crates", "worktrail-core", "src", "pages");
mkdirSync(pages, { recursive: true });
const out = {
  [join(pages, "workstreams.css")]: between(streams, "<style>", "</style></head><body>", "its style"),
  [join(pages, "workstreams.body.html")]: between(streams, "</style></head><body>\n", '\n<script type="application/json" id="data">', "its body"),
  [join(pages, "workstreams.js")]: lastScript(streams),
  [join(pages, "story.css")]: between(story, "<style>", '\nbody:not([data-lang="en"])', "its style"),
  [join(pages, "story.js")]: lastScript(story),
};
const module = readFileSync(join(upstream, "dist", "src", "workstreamPage.js"), "utf8");
const covers = between(module, "const COVERS = `", "`;\n", "the covers script");
out[join(here, "..", "crates", "worktrail-platform", "src", "covers.jxa")] = new Function(`return \`${covers}\`;`)();
for (const [file, text] of Object.entries(out)) {
  writeFileSync(file, text);
  console.log(`${text.length}\t${file}`);
}
rmSync(base, { recursive: true, force: true });
