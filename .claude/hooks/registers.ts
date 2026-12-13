#!/usr/bin/env node
// The request-registers policy as plain Claude Code hooks (.claude/settings.json), so it holds
// when the request-registers mod is not reached: another plugin that handles the same events
// first can pass them on without it, and then nothing is logged.
//
//   registers.ts prompt   UserPromptSubmit: logs the prompt in registers/prompt-log.md as P-NNN
//                         and tells Claude to register it.
//   registers.ts stop     Stop: refuses to end the turn while no register names the latest prompt.
//
// The entry format is the mod's (hooks/lib.ts: entry, isLastEntry), so when both run the prompt
// is logged once. A project without registers/prompt-log.md is left alone.
import { appendFileSync, existsSync, readFileSync } from "node:fs";
import { join } from "node:path";

const REGISTERS = [
  ["requirements.md", "REQ"],
  ["bugs.md", "BUG"],
  ["working-process.md", "WP"],
  ["other-cases.md", "OTH"],
] as const;

interface HookInput {
  cwd?: string;
  prompt?: string;
  stop_hook_active?: boolean;
}

function promptId(n: number): string {
  return `P-${String(n).padStart(3, "0")}`;
}

function lastNumber(log: string): number {
  let last = 0;
  for (const m of log.matchAll(/^## P-(\d+)\b/gm)) last = Number(m[1]);
  return last;
}

function quote(prompt: string): string {
  return prompt.replace(/\n+$/, "").split("\n").map((line) => (line === "" ? ">" : `> ${line}`)).join("\n");
}

/** The id of the log's last entry when it is this prompt (the mod, or an earlier run, logged it). */
function alreadyLogged(log: string, prompt: string): string | undefined {
  const at = [...log.matchAll(/^## (P-\d+)\b.*$/gm)].pop();
  if (!at || at.index === undefined) return undefined;
  const last = log.slice(at.index + at[0].length).split("\n").filter((l) => l.startsWith(">")).map((l) => (l === ">" ? "" : l.replace(/^> ?/, ""))).join("\n");
  const norm = (text: string): string => text.replace(/\s+$/gm, "").replace(/\n+$/, "");
  return norm(last) === norm(prompt) ? at[1] : undefined;
}

function timestamp(): string {
  const now = new Date();
  const pad = (n: number): string => String(n).padStart(2, "0");
  const offset = -now.getTimezoneOffset();
  const zone = `${offset < 0 ? "-" : "+"}${pad(Math.floor(Math.abs(offset) / 60))}${pad(Math.abs(offset) % 60)}`;
  return `${now.getFullYear()}-${pad(now.getMonth() + 1)}-${pad(now.getDate())} ${pad(now.getHours())}:${pad(now.getMinutes())}:${pad(now.getSeconds())} ${zone}`;
}

function itemsFor(id: string, dir: string): string[] {
  const named = new RegExp(`\\b${id}\\b`);
  const items: string[] = [];
  for (const [file, prefix] of REGISTERS) {
    const path = join(dir, file);
    if (!existsSync(path)) continue;
    for (const line of readFileSync(path, "utf8").split("\n")) {
      const m = line.match(new RegExp(`^\\|\\s*(${prefix}-\\d+)\\s*\\|(.*)$`));
      if (m && named.test(m[2] ?? "")) items.push(m[1] as string);
    }
  }
  return items;
}

const mode = process.argv[2];
const input = JSON.parse(readFileSync(0, "utf8") || "{}") as HookInput;
const root = process.env["CLAUDE_PROJECT_DIR"] ?? input.cwd ?? process.cwd();
const dir = join(root, "registers");
const logPath = join(dir, "prompt-log.md");

if (!existsSync(logPath)) process.exit(0);
const log = readFileSync(logPath, "utf8");

if (mode === "prompt") {
  const prompt = input.prompt ?? "";
  // Notices of background work are not the person's requests.
  if (prompt.trim() === "" || prompt.includes("<task-notification>")) process.exit(0);
  const at = timestamp();
  let id = alreadyLogged(log, prompt);
  if (id === undefined) {
    id = promptId(lastNumber(log) + 1);
    appendFileSync(logPath, `\n## ${id} — ${at}\n\n${quote(prompt)}\n`);
  }
  // What a UserPromptSubmit hook prints is given to Claude with the prompt.
  process.stdout.write(
    [
      `Request ${id} was received at ${at} and logged verbatim in ${logPath}.`,
      "Before you answer, register it (the request-registers policy):",
      "- Classify each item in the request: a requirement (something the project must do), a bug (something that does not work), a working-process instruction (how the work is done), or another case (a question, a one-off action, a decision, a declined request). One request can hold several items of different kinds.",
      `- Add one row per item to ${join(dir, "requirements.md")} (REQ-NNN), bugs.md (BUG-NNN), working-process.md (WP-NNN) or other-cases.md (OTH-NNN), using the next free number, the requested time ${at} and the prompt id ${id}.`,
      "- When the work on an item finishes, update its status and notes. Record bugs you find while working in bugs.md too, marked as found while working on the request.",
      `The turn cannot end until a register row names ${id}.`,
    ].join("\n") + "\n",
  );
} else if (mode === "stop") {
  const n = lastNumber(log);
  // Refused once, the next stop of the same turn passes, so a turn that cannot register never loops.
  if (n === 0 || input.stop_hook_active === true) process.exit(0);
  const id = promptId(n);
  if (itemsFor(id, dir).length === 0) {
    process.stdout.write(JSON.stringify({
      decision: "block",
      reason: `${id}, the latest prompt in ${logPath}, is not named in any register. Add its items to requirements.md, bugs.md, working-process.md or other-cases.md in ${dir} (one row per item, with the prompt's time and ${id}), then finish.`,
    }));
  }
} else {
  process.stderr.write("registers.ts: use `prompt` or `stop`.\n");
  process.exit(2);
}
