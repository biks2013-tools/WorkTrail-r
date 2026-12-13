#!/usr/bin/env node
const fs = require("node:fs"), path = require("node:path");
const [group, command, id, ...rest] = process.argv.slice(2);
fs.appendFileSync(path.join(__dirname, "calls.log"), [group, command, id].join(" ") + "\n");
const people = { from: { name: "Άννα", address: "anna@example.com" }, to: [{ name: "Me", address: "me@example.com" }], cc: [] };
const messages = {
  m1: { id: "m1", conversationId: "c1", subject: "Προσφορά: φάση 1", sent: "2026-11-02T09:15:00Z", received: "2026-11-02T09:15:05Z",
        webLink: "https://example.com/m1", protected: false, hasAttachments: true, body: "Συνημμένη η προσφορά για το kickoff.", ...people,
        attachments: [{ id: "a1", name: "offer.pdf", size: 5, contentType: "application/pdf", kind: "file" },
                      { id: "a2", name: "plan.xlsx", size: 4, contentType: "application/xlsx", kind: "file" }] },
  m2: { id: "m2", conversationId: "c1", subject: "RE: Προσφορά: φάση 1", sent: "2026-11-03T10:00:00Z", received: "2026-11-03T10:00:02Z",
        webLink: "https://example.com/m2", protected: false, meetingRequest: true, hasAttachments: false, body: "Συμφωνώ.", attachments: [], ...people },
};
const fail = (message) => { process.stderr.write(JSON.stringify({ error: { kind: "not-found", message } })); process.exit(1); };
// Where each message is: its id now (Outlook changes it when the message moves) and its folder.
const stateFile = path.join(__dirname, "mailbox.json");
const state = fs.existsSync(stateFile) ? JSON.parse(fs.readFileSync(stateFile, "utf8")) : { m1: { id: "m1", folder: "f-inbox" }, m2: { id: "m2", folder: "f-inbox" } };
const save = () => fs.writeFileSync(stateFile, JSON.stringify(state));
const baseOf = (current) => Object.keys(state).find((b) => state[b].id === current);
const now = (base) => ({ ...messages[base], id: state[base].id, folderId: state[base].folder });
// The mailbox's folders, flat as the real mail command lists them; kept in a file once one is made or moved.
const foldersFile = path.join(__dirname, "folders.json");
const folders = fs.existsSync(foldersFile) ? JSON.parse(fs.readFileSync(foldersFile, "utf8")) : [
  { id: "f-inbox", name: "Inbox", wellKnownName: "inbox", parentId: "root" }, { id: "f-x", name: "Project X", parentId: "f-inbox" },
  { id: "f-arch", name: "Archive", parentId: "root" }, { id: "f-prop", name: "Πρόταση", parentId: "f-arch" },
  { id: "f-bin", name: "Διαγραμμένα", wellKnownName: "deleteditems", parentId: "root" }, { id: "f-bin-old", name: "Old", parentId: "f-bin" }];
const pathOf = (f) => (f.parentId === "root" ? f.name : pathOf(folders.find((p) => p.id === f.parentId)) + "/" + f.name);
const listed = () => { const out = []; const walk = (parent) => { for (const f of folders.filter((x) => x.parentId === parent)) { out.push(f); walk(f.id); } }; walk("root"); return out; };
if (group === "folders" && command === "list") {
  console.log(JSON.stringify(listed().map((f) => ({ ...f, path: pathOf(f), childFolders: folders.filter((x) => x.parentId === f.id).length }))));
}
else if (group === "folders" && command === "create") {
  const parentId = rest[0] === "--parent" ? rest[1] : "root";
  const made = { id: "f-new" + folders.length, name: id, parentId };
  folders.push(made);
  fs.writeFileSync(foldersFile, JSON.stringify(folders));
  fs.appendFileSync(path.join(__dirname, "calls.log"), "made folder " + id + " in " + parentId + "\n");
  console.log(JSON.stringify({ id: made.id, name: made.name, parentId }));
}
else if (group === "folders" && command === "move") {
  const to = rest[rest.indexOf("--to") + 1];
  folders.find((f) => f.id === id).parentId = to === "msgfolderroot" ? "root" : to;
  fs.writeFileSync(foldersFile, JSON.stringify(folders));
  fs.appendFileSync(path.join(__dirname, "calls.log"), "moved folder " + id + " to " + to + "\n");
  console.log(JSON.stringify({ id, movedTo: to }));
}
else if (group === "folders" && command === "rename") {
  folders.find((f) => f.id === id).name = rest[0];
  fs.writeFileSync(foldersFile, JSON.stringify(folders));
  fs.appendFileSync(path.join(__dirname, "calls.log"), "renamed folder " + id + " to " + rest[0] + "\n");
  console.log(JSON.stringify({ id, name: rest[0] }));
}
else if (group === "folders") fail("the stand-in has no folders " + command);
else if (group === "messages" && command === "move") {
  const ids = [id, ...rest].filter((v, i, all) => v !== "--to" && all[i - 1] !== "--to");
  const to = rest[rest.indexOf("--to") + 1];
  const newIds = {};
  for (const old of ids) { const b = baseOf(old); state[b] = { id: b + "@" + to, folder: to }; newIds[old] = state[b].id; }
  save();
  fs.appendFileSync(path.join(__dirname, "calls.log"), "moved " + ids.join(",") + " " + to + "\n");
  console.log(JSON.stringify({ succeeded: ids, failed: [], newIds, folder: to }));
}
else if (group === "messages" && command === "list") {
  // The messages of one folder, as the mailbox lists them (no body).
  const folder = rest[rest.indexOf("--folder") + 1] ?? (id === "--folder" ? rest[0] : undefined);
  console.log(JSON.stringify({ messages: Object.keys(state).filter((b) => state[b].folder === folder).map(now).map(({ body, attachments, ...m }) => m) }));
}
else if (group === "messages" && command === "get" && state.down) { process.stderr.write(JSON.stringify({ error: { kind: "GraphError", message: "Microsoft Graph error 429: throttled" } })); process.exit(1); }
else if (group === "messages" && command === "get") { const b = messages[id] && !fs.existsSync(stateFile) ? id : baseOf(id); b ? console.log(JSON.stringify(now(b))) : fail("No message " + id); }
else if (group === "messages" && command === "thread") { console.log(JSON.stringify({ conversationId: "c1", messages: [{ id: "m1" }, { id: "m2" }] })); }
else if (group === "messages" && command === "search" && id.startsWith("--")) {
  // A search by period and sender only (finding a message whose id changed).
  const all = [id, ...rest];
  const opt = (name) => (all.includes(name) ? all[all.indexOf(name) + 1] : undefined);
  const hits = Object.keys(messages).map(now).filter((m) => m.received.slice(0, 10) >= opt("--after") && m.received.slice(0, 10) < opt("--before")
    && (!opt("--from") || m.from.address === opt("--from"))).map(({ body, attachments, ...m }) => m);
  console.log(JSON.stringify(hits.length > 0 ? { count: hits.length, messages: hits } : { count: 0 }));
}
else if (group === "messages" && command === "search") {
  // Like the mailbox, one search returns only the newest few (here 1); --before reaches further back.
  const before = rest.includes("--before") ? rest[rest.indexOf("--before") + 1] : "9999";
  const after = rest.includes("--after") ? rest[rest.indexOf("--after") + 1] : "0000";
  const hits = Object.values(messages).filter((m) => m.subject.includes(id) && m.received.slice(0, 10) < before && m.received.slice(0, 10) >= after)
    .sort((a, b) => b.received.localeCompare(a.received)).slice(0, 1)
    .map(({ body, attachments, ...m }) => ({ ...m, preview: body, folderPath: "Inbox" }));
  // Like m365mail, no "messages" when nothing matches.
  console.log(JSON.stringify(hits.length > 0 ? { count: hits.length, messages: hits } : { count: 0 }));
}
else if (group === "drafts") {
  // Drafts as m365mail keeps them: made, read, changed and sent; the standard Cc is added to every new one.
  const all = process.argv.slice(4);
  const TAKES = ["--subject", "--to", "--cc", "--bcc", "--attach", "--body-file", "--format"];
  const many = (name) => all.flatMap((v, i) => (all[i - 1] === name ? [v] : []));
  const one = (name) => many(name)[0];
  const positional = all.filter((v, i) => !v.startsWith("--") && !TAKES.includes(all[i - 1]));
  const draftsFile = path.join(__dirname, "drafts.json");
  const drafts = fs.existsSync(draftsFile) ? JSON.parse(fs.readFileSync(draftsFile, "utf8")) : {};
  const keep = () => fs.writeFileSync(draftsFile, JSON.stringify(drafts));
  const who = (list) => list.map((address) => ({ name: address.split("@")[0], address }));
  const files = (list) => list.map((file) => ({ id: "att-" + path.basename(file), name: path.basename(file), size: fs.statSync(file).size }));
  const typed = () => (one("--body-file") === "-" ? fs.readFileSync(0, "utf8") : undefined);
  const print = (d) => console.log(JSON.stringify({ ...d, warnings: d.to.length + d.cc.length + d.bcc.length === 0 ? ["no recipients"] : [] }));
  if (["new", "reply", "reply-all", "forward"].includes(command)) {
    const of = command === "new" ? undefined : messages[positional[0]];
    if (command !== "new" && !of) fail("No message " + positional[0]);
    const d = { id: "d" + (drafts._n = (drafts._n ?? 0) + 1), subject: one("--subject") ?? (command === "forward" ? "FW: " : "RE: ") + of.subject,
      to: who(many("--to")).concat(of && command !== "forward" ? [of.from] : []), cc: who(many("--cc")).concat(who(["standard@example.com"])), bcc: who(many("--bcc")),
      attachments: files(many("--attach")), authored: typed() ?? "", hasQuotedOriginal: command !== "new", body: (typed() ?? "") + "\n-- \nSignature" };
    drafts[d.id] = d; keep();
    if (command === "new") fs.writeFileSync(path.join(__dirname, "draft.json"), JSON.stringify({ subject: d.subject, to: many("--to"), attach: many("--attach") }));
    print(d);
  } else {
    const d = drafts[positional[0]];
    if (!d) fail("No draft " + positional[0]);
    if (command === "get") print(d);
    else if (command === "update") {
      if (one("--subject") !== undefined) d.subject = one("--subject");
      for (const kind of ["to", "cc", "bcc"]) if (many("--" + kind).length > 0) d[kind] = who(many("--" + kind));
      d.attachments.push(...files(many("--attach")));
      const text = typed();
      if (text !== undefined) { d.authored = text; d.body = text + "\n-- \nSignature"; }
      keep(); print(d);
    } else if (command === "detach") { d.attachments = d.attachments.filter((a) => !positional.slice(1).includes(a.name)); keep(); print(d); }
    else if (command === "send") {
      if (!all.includes("--confirm")) fail("drafts send needs --confirm");
      const send = () => { delete drafts[d.id]; keep(); fs.appendFileSync(path.join(__dirname, "calls.log"), "sent " + d.id + " to " + d.to.concat(d.cc, d.bcc).map((p) => p.address).join(",") + "\n");
        console.log(JSON.stringify({ sent: d.id, subject: d.subject, recipients: d.to.concat(d.cc, d.bcc).map((p) => p.address) })); process.exit(0); };
      // With a file "slow" beside it, the send waits like the undo-send delay: a signal in that time cancels it.
      if (fs.existsSync(path.join(__dirname, "slow"))) {
        process.on("SIGTERM", () => { fs.appendFileSync(path.join(__dirname, "calls.log"), "cancelled " + d.id + "\n"); console.log(JSON.stringify({ cancelled: d.id, subject: d.subject, draftKept: true })); process.exit(0); });
        fs.writeFileSync(path.join(__dirname, "waiting"), "");
        setTimeout(send, 20000);
      } else send();
    } else fail("unexpected drafts " + command);
  }
}
else if (group === "open" && command === "folder") { fs.appendFileSync(path.join(__dirname, "calls.log"), "opened folder " + id + "\n"); }
else if (group === "open" && command === "draft") { fs.appendFileSync(path.join(__dirname, "calls.log"), "opened " + id + "\n"); console.log(JSON.stringify({ opened: id })); }
else if (group === "attachments" && command === "download") {
  const out = rest[rest.indexOf("--out") + 1];
  const ids = rest.flatMap((value, i) => (rest[i - 1] === "--id" ? [value] : []));
  fs.mkdirSync(out, { recursive: true });
  const saved = messages[id].attachments.filter((a) => ids.length === 0 || ids.includes(a.id)).map((a) => {
    const file = path.join(out, a.name); fs.writeFileSync(file, "x".repeat(a.size)); return { id: a.id, path: file, size: a.size };
  });
  console.log(JSON.stringify(saved));
} else fail("unexpected " + group + " " + command);
