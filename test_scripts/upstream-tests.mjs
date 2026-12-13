// Runs upstream's own test file against worktrail (docs/design/project-design.md, section 11; plan 001, phase 5).
//
// Upstream's built test file (../worktree/dist/test/cli.test.js) is read, never changed: a copy is written into a
// temporary folder with the substitutions below (this program in place of Node plus upstream's script; this
// program's names for the settings and the tool's folder), and `node --test` runs the copy.
//
//   node test_scripts/upstream-tests.mjs <path to worktrail> [--only <text of a test's name>] [--list]
//
// A test that cannot be held against a program (it imports upstream's own modules) is left out by name, with the
// reason, in LEFT_OUT; where it is covered instead is said there. Nothing is left out silently: the names are
// printed at the end.
import { spawnSync } from "node:child_process";
import { existsSync, mkdtempSync, readFileSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";

const here = dirname(fileURLToPath(import.meta.url));
const upstream = resolve(here, "..", "..", "worktree");
const source = join(upstream, "dist", "test", "cli.test.js");
const [binary, ...rest] = process.argv.slice(2);
if (!binary || !existsSync(binary)) {
  console.error("usage: node test_scripts/upstream-tests.mjs <path to worktrail> [--only <text>] [--list]");
  process.exit(2);
}
if (!existsSync(source)) {
  console.error(`error: upstream's built tests are not at ${source} (build Worktree; nothing of it is built from here).`);
  process.exit(2);
}

/** Tests that are not run against the program, each with why and what holds the same ground here. */
const LEFT_OUT = new Map([
  ["the web: which addresses are public, and the text of a page", "imports upstream's web.js and calls its functions: nothing of the program is run. Held by crates/worktrail-core/tests/web_vectors.rs, from the same inputs"],
  ["the skill names only commands that exist", "reads upstream's skills/worktree/SKILL.md, which teaches upstream's command; worktrail has no skill of its own yet (phase 8)"],
]);

/** The substitutions, in order: [what, with, why]. A text is replaced everywhere it stands. */
const SUBSTITUTIONS = [
  ['"../src/lib/zip.js"', JSON.stringify(pathToFileURL(join(upstream, "dist", "src", "lib", "zip.js")).href), "upstream's ZIP reader, which the tests use to look into made files"],
  ['const MAIN = join(dirname(fileURLToPath(import.meta.url)), "..", "src", "main.js");', `const MAIN = ${JSON.stringify(resolve(binary))};`, "the program under test"],
  ["(process.execPath, [MAIN, ", "(MAIN, [", "a program is run, not Node with a script"],
  [
    'w.run("config", "set", "WORKTREE_APP_AGENT", agent);',
    'w.run("config", "set", "WORKTREE_APP_AGENT", agent); w.run("config", "set", "WORKTREE_APP_NODE", process.execPath);',
    "upstream runs the assistant's program with the Node that runs upstream; worktrail is not run by Node and is told which Node to use (WORKTRAIL_APP_NODE)",
  ],
  [
    'w.run("skill", "add", fakeDeckSkill(w.home));',
    'w.run("skill", "add", fakeDeckSkill(w.home)); w.run("config", "set", "WORKTREE_APP_NODE", process.execPath);',
    "upstream runs the scripts of decks with the Node that runs upstream; worktrail is told which Node to use (WORKTRAIL_APP_NODE)",
  ],
  ["WORKTREE_", "WORKTRAIL_", "the settings' names (design 3.5)"],
  ['".tool-agents", "worktree"', '".tool-agents", "worktrail"', "the tool's folder (design 3.5)"],
];

let text = readFileSync(source, "utf8");
for (const [what, by, why] of SUBSTITUTIONS) {
  if (!text.includes(what)) {
    console.error(`error: upstream's test file no longer holds ${JSON.stringify(what)} (${why}): the substitutions need a look.`);
    process.exit(2);
  }
  text = text.split(what).join(by);
}
for (const [name] of LEFT_OUT) {
  const start = `test(${JSON.stringify(name)}, `;
  if (!text.includes(start)) {
    console.error(`error: upstream has no test named ${JSON.stringify(name)} any more: LEFT_OUT needs a look.`);
    process.exit(2);
  }
  text = text.replace(start, `test.skip(${JSON.stringify(name)}, `);
}
const names = [...text.matchAll(/^test(?:\.skip)?\("((?:[^"\\]|\\.)*)"/gm)].map((m) => JSON.parse(`"${m[1]}"`));
if (rest.includes("--list")) {
  for (const name of names) console.log(name);
  process.exit(0);
}
const dir = mkdtempSync(join(tmpdir(), "worktrail-upstream-tests-"));
const copy = join(dir, "cli.test.mjs");
writeFileSync(copy, text);
const only = rest.includes("--only") ? ["--test-name-pattern", rest[rest.indexOf("--only") + 1]] : [];
const ran = spawnSync(process.execPath, ["--test", "--test-reporter", "spec", ...only, copy], { stdio: "inherit", env: { PATH: process.env.PATH ?? "", HOME: dir, TMPDIR: process.env.TMPDIR ?? "" } });
console.log(`\n${names.length} tests of upstream's; ${LEFT_OUT.size} left out by name:`);
for (const [name, why] of LEFT_OUT) console.log(`  - ${name}\n      ${why}`);
console.log(`the copy that ran: ${copy}`);
process.exit(ran.status ?? 1);
