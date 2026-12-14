<structure-and-conventions>
## Structure & Conventions — Documentation Map

<!-- Maintained automatically. The master copy is block/structure-and-conventions.md in
     the structure-and-conventions Claude Code plugin (repository
     BikS2013-coding-agents/structure-and-conventions-repo), which checks this copy at
     every session start and brings it up to date — edit the master, never this block. The block is committed with the repository on
     purpose: it tells anyone (human or agent) working with this repo where the
     project's documentation lives and how to read and maintain it. -->

### Where the documentation lives

- `docs/plans/` — every plan, one file per plan, named `plan-NNN-<indicative-description>.md`.
- `docs/design/` — all other planning and design documents:
  - `project-design.md` — the complete, always-current project design; update it with every new design or design change.
  - `project-functions.md` — the registry of all functional requirements and feature descriptions.
  - `configuration-guide.md` — the project's configuration guide, when one exists (structure below).
- `docs/reference/` — all reference material collected for the project.
- `docs/refined_requests/` — every refined request specification (create the folder if missing), one file per request named `refined-request-NNN-<slug>.md`. `NNN` is a zero-padded three-digit sequential number: the next number is the highest `NNN` already present in the folder plus one, starting at `001` — and when the category has an archive history branch, the archive's numbering counts too (see "Archiving historical documents" below). `<slug>` is the request slug reused by all downstream artifacts of the same request.
- `docs/prompts/` — every prompt created while working on the project (create the folder if missing), one file per prompt named `NNN-<indicative-description>.md`. `NNN` is a zero-padded three-digit sequential number: the next number is the highest `NNN` already present in the folder plus one, starting at `001` — and when the category has an archive history branch, the archive's numbering counts too (see "Archiving historical documents" below). The description states the prompt's use and purpose.
- `docs/tools/<tool-name>.md` — one dedicated documentation file per project tool.
- `test_scripts/` — every test script goes here; create the folder if it doesn't exist.
- `Issues - Pending Items.md` (project root) — the register of every issue, pending item, inconsistency, or discrepancy detected while working on the project. Pending items come first (most critical and important on top), completed items after. Whenever a defect or issue is fixed, check this file for an item to remove.

### How to use the documentation

- Every time an issue is solved, it must be resolved AND both the issue and the solution must be thoroughly documented.
- This file's "Tools" section (when present) lists each project tool with a one-or-two-sentence description of what it is capable of and the relative path to its dedicated documentation file under `docs/tools/` — retrieve the full documentation from there whenever it is needed. Full tool documentation must never be inlined into this file.
- Before writing any code script, consult the "Tools" section and the documentation under `docs/tools/` to check whether the planned code fits the scope of an existing tool. If so, implement it as an extension of that tool; otherwise build a generic, abstract version of the code as a new tool in the project's toolset, document it under `docs/tools/`, and reference it in the "Tools" section. The goal is to progressively grow the tools needed to test, evaluate, generate data, collect information, etc., and reuse them consistently.

### Archiving historical documents (history branches)

- A project MAY move accumulated historical, write-once process artifacts — deployment reports, codebase scans, refined requests, plans, session handoffs, and similar — off the default branch to keep its documentation lean. Living, authoritative documents (`project-design.md`, `project-functions.md`, the guides, tool docs, the issue register) are never archived.
- Each archived category gets a dedicated **orphan, docs-only branch** named `<category>-history`, whose tree contains ONLY that category's files at their original repository paths — so retrieval paths never change: `git show <category>-history:<original-path>`, no branch switching required. A pointer note/README stays in the category's folder on the default branch stating the branch name, the retrieval command, and (for numbered categories) the next number. Archive branches are append-only: never rebase, rewrite, delete, or merge them.
- **Numbering across the archive**: for every `NNN`-numbered folder, the next number is `max(highest NNN in the folder, highest NNN on the category's archive branch) + 1`. Before creating the FIRST document of a numbered category, check whether an archive branch exists for it (the folder's README/pointer note, or `git branch --list --all '*-history'`) and continue from the archive's highest number — never restart at `001`, never reuse an archived number. The archive branch is authoritative over the pointer note's recorded "next number" if they disagree.
- **Migration** runs in a temporary linked worktree so the main checkout — and any uncommitted changes in it — is never disturbed: `git worktree add <tmp> <category>-history` (first-time archiving: `git worktree add --detach <tmp> <default-branch>`, then inside it `git switch --orphan <category>-history` and `git checkout <default-branch> -- <category-paths>`); bring the new artifacts over at their original paths and commit ONLY the category's files; then on the default branch `git rm` the migrated files, update the pointer note, and commit referencing the archive commit. Verify with `git ls-tree -r <category>-history --name-only` and a `git show` spot-check.
- The project's concrete category → branch registry (which categories are archived, under which branch names) is project-specific and lives OUTSIDE this synced block — typically a "Document Archiving Strategy" section in the project's CLAUDE.md.

<configuration-guide>
- A configuration guide, when requested, is created at `docs/design/configuration-guide.md` and explains:
  - When multiple configuration options exist (config file, env variables, CLI params, etc.), what the options are and the priority of each one.
  - The purpose and use of each configuration variable.
  - How the user can obtain such a configuration variable.
  - The recommended approach for storing or managing the variable.
  - Which options exist for the variable and what each option means for the project.
  - Any default value the parameter has.
  - For configuration parameters that expire (e.g., PAT keys, tokens), propose adding a parameter that captures the expiration date, so the app or service can proactively warn users to renew.
</configuration-guide>

</structure-and-conventions>

# WorkTrail-r

Worktree (`../worktree`) in Rust: a core and a command line that are separate from every user interface, a GPUI
user interface for Linux and Windows, and the same core for the SwiftUI app on macOS.

State (2026-12-12): phases 0 to 5 of the plan (five crates, all 162 commands; upstream's whole test file passes against `worktrail`; the mailbox, LibreOffice, the assistant's program, the terminal and the deck scripts only through stand-ins; the program has never run on the real data folder, and pointing the Swift app at it is the user's decision). Start with `docs/design/project-design.md`; the order of work is in
`docs/plans/plan-001-port-to-rust.md`; what is open is in `Issues - Pending Items.md`.

## Layout

- `crates/worktrail-contract` — the JSON shapes (answers of the commands, error body).
- `crates/worktrail-office` — the formats read and written apart from the tree: `zip`, `ooxml_read`, `ooxml_write` (Word, Excel, PowerPoint from text), `office_diagram`, `picture`, `js` (JavaScript's numbers and white space); pure, no tree and no clock.
- `crates/worktrail-core` — `brand`, `errors`, `config`, `ports`, the domain modules (private; one per upstream file),
  and `ops` (the only door: one function per command).
- `crates/worktrail-platform` — what the core's ports are on a real machine: `mail.rs` (`ProcessMail`) and `machine.rs` (`Machine`: Quick Look, LibreOffice, PDFKit through `osascript`). The core must not depend on it (`tests/layers.rs`).
- `crates/worktrail` — the command line: `args.rs` (arguments as Node's `parseArgs`), `commands.rs` (arguments to
  operations; `PORTED` names them all, and a command not there would answer `not-ported`), `help.txt` and `commands.json` (upstream's, names changed).
- `crates/worktrail` is a library too (`src/lib.rs`): `Engine::call(argv, &Given)` runs one command in process through the same table as the program, with the settings, home and working folder it was built with; `Given` carries the input for "-" and the listener of `--progress` steps (never the process's own unless `main.rs` gives them). In tests build an `Engine` by hand; never `Engine::of_process()`.
- `crates/worktrail-view` — everything of the app that is not drawing (phase 6; design section 5). It reaches the tree only through its trait `Commands` (a command's words in, its JSON out) and reads the JSON with `models` (ported from upstream's `Models.swift`); it never names the `worktrail` crate. `workspace` (one window: upstream's `AppModel`), `desk` (what is one for the app: windows, the one assistant, Show Hidden), `explorer` (rows of the Project Explorer, keys, order), `pages` (what the two HTML pages may ask: only what the command listed), `sheets`, `places` (synced folders, launch flags, which links may be opened), `assistant` (`talks`: conversations, confirmations, tasks, health; the agent's program is behind `Agent` / `Transport`, phase 8), `activity`, `markup`, `email_text`, `text_content`, `document_view`, `threads`, `order`, `format`, `shortcuts`, `memory` (`Store`), `split_memory`, `paste`, `prompt_history`, `worker`. Tests in `tests/` (`common/mod.rs`: `Bench`, a temporary tree with a hand-built `Engine` and the stand-in mailbox; `FakeAgent`, `Wire`, `Hand`). A change of a command's JSON needs the matching change in `models`.
- `crates/worktrail/tests/parity.rs`, `test_scripts/parity.sh` — the side-by-side check against upstream. A newly
  ported command gets its steps there.
- `upstream/worktree.json` — what was ported from, with the hash of every upstream file. The tag `worktrail-r-base` in `../worktree` marks that commit: Worktree's later changes are reviewed and brought in from it (`git -C ../worktree diff worktrail-r-base`); see `Issues - Pending Items.md`.

- `apps/gpui` — the GPUI application (phase 7, far on and not done: `docs/reference/phase7-checklist.md`; design section 13, "The GPUI application"): crate `worktrail-gpui`, program `worktrail-app`. **A Cargo workspace of its own** (the root has `exclude = ["apps"]`): its own `Cargo.lock` (956 crates) and its own audit, so `cargo test` at the root does not build it. `engine.rs` (`Commands` over `Engine`, in process), `start.rs` (preferences in `~/.tool-agents/worktrail/app-preferences.json`, the `Desk`, `NoAgent` until phase 8), `shell.rs` (a main window), `forms.rs` (the sheets: a form in front of the window made for the model's `ActiveSheet`, or for a name the window asks for by itself, `Local`; Return does it, Escape closes it), `keys.rs` (the hot keys: `ShortcutAction` bound to `Operate`, the menu bar, the changes kept in the preferences), `settings.rs` (the Settings window; its General page, drawn from `config show` and saved through `config set` / `unset`, and its Hot Keys page), `prompts.rs` (the editor of the user's prompts at one level, on the Prompts page of Settings and in a node's settings sheet, where Return and Escape are first the editor's: `took_return`, `took_escape`; through `Workspace::prompts` / `change_prompts`), a node's mailbox folder (`Local::MailboxFolder`, `mailbox` in `forms.rs`) is a setting of the node, and no button of the application changes the mailbox; a sheet whose only field is a filter leaves the keys in it; the review of older attachments (`review` in `forms.rs`) changes only flags, through `settle_review`; the sheet "Send documents by email" (`mailing` in `forms.rs`) reaches the mailbox only through `doc mail`, which makes a draft and never sends: do not give the application another way to write to the mailbox; a sheet that draws no field holds the keys itself (`Form::keys` in `forms.rs`): a new sheet must leave the keys in something that is drawn, or Return and Escape do not reach it; `adopt.rs` (`FoldersSheet`: the sheet "Which folders are in the tree"; what it decides is `worktrail_view::folders::ScanModel`, tested without a window, and the sheet only draws it and reads the folders in the background), the Project Explorer put away (`explorer_hidden` in `shell.rs`, `view.explorer.hidden` in the preferences; drawn anyway while no node is shown, and `render` takes the keys out of it when it is not drawn: a window whose keys rest in something undrawn hears no operation), `forms.rs`'s `Linking` (the sheet that links meetings: untype's recordings read in the background, its two ticks kept in the preferences under the Swift app's keys; a row's action with "Include nodes inside" on must name the item's own node, never the selected one: a test checks it), `models.rs` (Settings ▸ Models: providers, their fields, trying a model and making it the assistant's, through `Talks` and `config set`), `start.rs`'s `CommandAgent` (the assistant for the settings only: catalog, test and choice through the tool's `assistant …` commands; no program is started until phase 8), `tools.rs` (Settings ▸ Tools: the assistant's tools and their switches, saved only by "Save" through `Workspace::switch_tools`), `page.rs` (the page view and its five guards: design 7.2), `examples/page_check.rs` (the page view against a hostile page and a loopback listener: run it after any change of `page.rs`), `tests/shell.rs` (windows without a screen: `#[gpui_kit::test]`, elements found by id through `.test_support()`). Build and test it from `apps/gpui` with `CARGO_TARGET_DIR=~/Library/Caches/worktrail-r/app-target` (about 2.5 GB). What is done and not: `docs/reference/phase7-checklist.md`. Since 2026-12-13 also: `lists.rs` (the rows of the five lists: chosen, keys, drag, what each remembers), `tabs.rs` (Files, Documents), `mailtab.rs` (Emails, Attachments, Meetings), `clean.rs` (disclaimers), `addemail.rs` (the Add Emails window), `owned.rs` (windows that belong to a main window, kept frames), `assistant.rs` (the assistant's pane: side panel or own window), `pagebar.rs` (the two pages' line, addresses and requests), `icons.rs` (the icons and the program's assets: an icon outside the kit's default set is added to `ExtraIcons`, or it is not drawn). A row's menu item whose title has tabs ("Move To\t“Folder”") is in a submenu (`lists::menu_of`). A window's test may play the assistant's program through `start::start_with`; it must never start a real one.

Build and test: `cargo build`, `cargo test`, `cargo clippy --all-targets`, `test_scripts/parity.sh` (the side-by-side check and the test that stopping a send cancels it; both need node, so `cargo test` alone skips them). Since phase 6 `cargo test` itself needs node: the tests of `worktrail-view` run the stand-in mail command.

Mail (phase 3): the core asks the mailbox only through the `Mail` port (`worktrail-core/src/ports.rs`); `worktrail-platform` runs the mail command as a program (`ProcessMail`), and `test_scripts/fake-agent.cjs` (a stand-in for the assistant's program in the application's tests: it answers `tools`, `catalog` and `test` with made-up lists and nothing else; those tests need Node on `PATH`) and `test_scripts/fake-mail.cjs` is upstream's stand-in mailbox, taken from its tests. The rules of the mailbox (nothing deleted or marked, a move only with a yes, `drafts send` only from `mail send` with `--confirm` and the hash, files attached only from the node) are held by `crates/worktrail-core/tests/mail_rules.rs`. Never run the program with the real mail command or the real data folder while it is being built: a manual check sets `WORKTRAIL_MAIL_COMMAND` to a copy of the stand-in and `WORKTRAIL_ROOT` to a temporary folder, with a cleared environment.

Making and reading documents (phase 4): `doc make`, `doc new`, `file render`, `file pictures`, `doc version changes`. The writers are in `worktrail-office` and must give upstream's parts text for text: `crates/worktrail-office/tests/ooxml_vectors.rs` compares them with `tests/vectors/ooxml.json`, which `node test_scripts/make-ooxml-vectors.mjs` takes from upstream's built code (run it again when upstream's `lib/ooxml-write.ts`, `lib/office-diagram.ts` or `lib/picture.ts` change; it also holds thousands of texts and diagrams drawn from a seed, and numbers spelled by hand: `serde_json` needs `float_roundtrip` to read them as JavaScript does). What the machine does goes through the ports `Svg`, `Renderer` and `Pdf` (`Context::with_machine`); the core's modules are `pictures`, `render`, `page_pictures`, `page_text`, `lineage` (only `words`, `changes`, `page_title` so far) and `version_changes`. Nothing is written beside a file: PDFs, pictures and page texts are kept in the tool's folder (`renditions/`, `page-pictures/`, `page-text/`). `tests/document_rules.rs` holds the rules with fakes; the side-by-side check uses `test_scripts/fake-soffice.sh` for LibreOffice. `file show` reads what upstream's command reads (no PDF): see `Issues - Pending Items.md`.

Workstreams, the story and the rest (phase 5). `lineage`, `workstreams`, `story` and the two pages (`workstream_page`, `story_page`): the ids of versions are hashes of text and must stay upstream's (`crates/worktrail-core/tests/story_vectors.rs` against `tests/vectors/story.json`, which `node test_scripts/make-story-vectors.mjs` takes from upstream's built code; it also holds the address of an email in Outlook on the web and a chapter's text as the page writes it). The fixed parts of the two pages (`crates/worktrail-core/src/pages/`) and the script that draws covers (`crates/worktrail-platform/src/covers.jxa`) are upstream's own, taken by `node test_scripts/extract-page-templates.mjs`: never edit them by hand, run the script again when upstream's pages change. The pages speak to the app as `messageHandlers.worktree`, upstream's name, because the app that shows them is upstream's. Everything of a story's text is escaped; only its own references become links (a rule test in `story_vectors.rs`). Other programs (the assistant's program, a terminal, untype-studio, the six deck scripts) run only through the `Programs` port (`SystemPrograms` in `worktrail-platform`); the web only through the `Web` port (`SystemWeb`, on `ureq` with its resolver replaced by one that answers only the addresses the core checked; `web_rules.rs`, `web_vectors.rs`, `make-web-vectors.mjs`). `WORKTRAIL_APP_NODE` names the Node.js that runs the assistant's program and the deck scripts (upstream uses the Node it runs in); no fallback. `test_scripts/upstream-tests.mjs <binary>` runs upstream's own test file against `worktrail` (a copy with the names changed; what it changes and the two tests it leaves out are listed in it, each with its reason). While building: `node claude` only with `--dry-run` or a stand-in, `meeting move / open`, `config check`, `config set`, `assistant …` and `deck …` only with a temporary `HOME`; no call to Tavily and no key read; `web read` of a public address only when the user asks.

View logic (phase 6): a view model has blocking methods, a snapshot (`view()`, `snapshot()`) and a callback when it changed; the application runs it on the window's `Worker` and calls `send_view`, `tick` and `refresh_soon` from its own timers (no runtime and no timer in the crate). The guards that live in it must keep their tests: a page's request only for what was listed, attachments only from the node's list, a confirmation's Return and Escape, no "Allow All" for a send, one assistant for the application, a synced folder only after a yes, links only http(s) and mailto.

## Rules

- Upstream is `../worktree`. Never change anything in it from this project. Its Rules section
  (`../worktree/CLAUDE.md`) is the list of requirements of the port: every guard there is code with a test in
  `worktrail-core`, never in a user interface.
- The layers of `docs/design/project-design.md` section 3 hold: nothing under `worktrail-core` depends on a user
  interface, an async runtime or the terminal; a user interface and the assistant reach the tree only through
  `worktrail-core::ops`.
- One upstream file is one Rust module with the same functions in the same order, starting with
  `//! Port of <path>`. The data on disk and the JSON of every command stay exactly upstream's.
- `worktrail-view` depends on `worktrail-core` and `worktrail-contract` only, reads no environment and no clock and starts no program (`worktrail-core/tests/layers.rs`); what it needs is given through its traits. Its tests never start the real assistant and never open or render anything; they do run the stand-in mail command (node) and, for the two pages, PDFKit through `osascript`, on their own temporary tree.
- No configuration fallbacks: a missing setting is an error naming the variable.
- The build folder is on a local disk (`CARGO_TARGET_DIR`), never on the shared volume.
- The program is never run against the real data folder or the real mailbox while it is being built: temporary
  folders and stand-ins only.
- Every crate added goes through the dependency-vetting procedure and gets a line in `Issues - Pending Items.md`.
- No version-control operation unless asked (`cargo new` and `cargo init` only with `--vcs none`).
- GPUI recipes that were checked on the same stack: `../rmail-tool/docs/reference/gpui-cookbook.md`.

- The application draws and nothing else: a decision belongs in `worktrail-view`, with its test there; the tree is reached only through `Commands`. Nothing of a command, and no reading of a file, on the window's thread.
- The page view (`apps/gpui/src/page.rs`) shows untrusted pages whose scripts run. Its five guards stand together (each closed something the others left open: plan 001, phase 7); do not remove or weaken one, do not add an address to the policy, and do not show a page on a system where the engine's two guards are not written and checked. A page is loaded only after the rule list is installed.
- An address a page goes to outside its folder (a click, a refresh, a script) is never followed in the page view and never opened without the user's yes: `Shell::page_went` asks with the system's alert (it answers Return and Escape whatever holds the keyboard), once per page. A question a page asks (earlier versions to History) is the system's alert too. The page view does not take the keyboard when it appears (`with_focused(false)`): without it the window's keys stopped after a page loaded.
- A window's frame is kept from `window_bounds()`, what it is opened with, never from `bounds()` (which counts the title bar: the window grew at every start).
- A window's test that reaches an act opening something outside (a file, the Finder, an address, a program) sets the global `shell::DryOpen` first: what would open is written down instead (the test platform cannot open anything, and a real program must never start from a test).
- Settings are saved only through the tool's `config set` / `config unset`; the application never writes the `.env` itself, sends a secret on the command's input and never reads one back. Opening a page of Settings runs no program of the user's: `config check` (which asks the mail command for its sign-in) runs only from its button. Of the sources of a setting the shell is the lowest and the tool's file is above it: a value saved in Settings holds over the shell's.
- An operation of the application gets its key only through the hot keys (`keys.rs`, `Shell::operate`), never a `KeyBinding` of its own; the exceptions are Return / Escape of confirmations and sheets, the Explorer's arrows and Return, ⌘Q and ⌘,. A new operation is a case of `ShortcutAction` in `worktrail-view` first.
- A menu item is an action with data (`NodeDo`, `RowDo` in `shell.rs`) handled on the window, so a test can ask for it without opening the menu; a new item needs its test that way. A row is named by what it is (a path; node and key for an email, node and folder for a recording), never by its place in the list.
- The node's side has keys of its own (`detail_focus`): a click there takes them from the Explorer, and after a question or a sheet they go back where they were. The window's tests (`apps/gpui/tests/shell.rs`) run the stand-in mail command and need Node on the `PATH`.
- Every confirmation of the application answers to Return (yes) and Escape (no): `Confirm` and `Cancel` on the window while a question is asked. A new one must have both, and a test.
- Run the application only isolated while it is being built: `env -i`, a temporary `HOME`, a temporary tree, the stand-in mail command, no assistant (see the plan's phase 7). Never on the user's tree or mailbox.

## Tools

- **worktrail** — WorkTrail-r's command line: Worktree (`../worktree`) in Rust, which tracks projects and topics as a tree of plain folders and answers as JSON. All 162 of upstream's commands are ported. See `docs/tools/worktrail.md`.

## Rule: register every request

Every request is recorded in `registers/` with the date and time it was made (see `registers/README.md`). Until
2026-12-13 WorkTrail-r's requests were registered in Worktree's registers (`../worktree/registers/`); its rows were
carried over here with their ids (Worktree P-271, REQ-232), and from now on they are made here only.

- Each prompt is logged verbatim in `registers/prompt-log.md` as `P-NNN` by the project hooks in `.claude/settings.json`
  (`.claude/hooks/registers.ts prompt`; `… stop` is the check at the end of a turn), a copy of Worktree's, and by the
  `request-registers` mod when it is reached. Keep the two in step with Worktree's when either changes.
- If a prompt arrives without the "Request P-NNN was received…" note, the hooks did not run: append the entry to
  `prompt-log.md` by hand, say so in the entry, and tell the user.
- Classify each item in the request and add one row per item to the matching register, with the prompt's time and id:
  `requirements.md`, `bugs.md`, `working-process.md`, `other-cases.md`. New ids continue from the highest number here.
- When an item is finished, update its status and notes. Also register bugs you find while working. A bug of
  Worktree's own code found here goes in Worktree's `bugs.md` (that is still the only thing changed upstream).
- A turn cannot end while the latest prompt is not registered (the Stop check).
