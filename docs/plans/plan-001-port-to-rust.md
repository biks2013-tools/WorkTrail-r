# Plan 001 — Worktree to Rust, on the redesigned architecture

Date: 2026-12-12. Request: Worktree P-245. Status: phases 0 to 6 done on 2026-12-12; phase 7 (the GPUI app) is far on and not done (on 2026-12-13, during step 1 of closing it (REQ-229): 609 of the checklist's 701 rows ticked, 72 of them naming a small part only compiled, 67 in part, 25 only compiled; the differences from the Swift app decided and the agreed ones done; nothing was run on Linux), and pointing the existing Swift app at `worktrail` (section 8, S1) is open to the user's decision. The architecture is in
[`../design/project-design.md`](../design/project-design.md); section numbers below refer to it.

This is about 32,000 lines of upstream code and 5,000 of tests. It is done in phases, each of which ends with
something that runs and is checked. It does not land in one sitting; the phases are the units to steer by.

## Phase 0 — decisions and ground

- The decisions of section 12 (A1 to A6).
- The workspace: `Cargo.toml`, the empty crates of section 3.2, `rustfmt.toml`, `.gitignore`, the build folder on a
  local disk (section 7). No git repository is made until asked.
- The tool's documents and settings folder through `/tool-conventions scaffold worktrail`.
- `upstream/worktree.json`: the baseline (commit, date, hashes of the files to port).
- The project's own registers and `CLAUDE.md`.
- Every crate added goes through the dependency-vetting procedure, with its line in `Issues - Pending Items.md`.

Done when: `cargo build` and `cargo test` pass on an empty workspace; the layering test of section 3.2 (rule 1) runs.

**Done 2026-12-12**, with these differences: only the crates that have code exist (contract, core, command line);
the project's own registers are not set up (requests are registered in Worktree's).

## Phase 1 — the contract, the foundation and the tree

Upstream: `errors.ts`, `config.ts`, `store.ts`, the tree commands of `main.ts` (`init`, `tree`, `scan`, `adopt`,
`refresh`, `top`, `node …`, `note …`, `ref …`, `check`), `search.ts` as far as nodes and notes.

- `worktrail-contract`: errors, the node, the tree, the results of these commands.
- `worktrail-core`: `brand`, `errors`, `config` (four tiers, no fallbacks), `store`, the operations table and the
  first operations, `ports` with `Clock` and `Ids`.
- `worktrail`: parsing from the table, `help`, `commands`, JSON output, exit codes.
- `parity/`: upstream's test file made to run a given command; the side-by-side script.

Done when: the parts of upstream's tests that use only these commands pass against `worktrail`; a tree written by
one program is read by the other.

**Done 2026-12-12**: 26 commands (`node claude` and `check` wait for `settings` and `meetings`; `search` for phase 5).
Instead of a copy of upstream's test file, the gate is the side-by-side check (`crates/worktrail/tests/parity.rs`,
`test_scripts/parity.sh`): about 150 steps given to both programs, with the same answers, exit codes and files.
The reading parts of `files`, `emails`, `meetings` and `documents` came forward, because `tree` and `node show`
count what a node holds. Request and answer types: the answers are typed in the contract; the requests are the
operations' own arguments. The table of 3.3 is, for now, upstream's own table of commands with the names changed.

## Phase 2 — files, documents, trash

Upstream: `files.ts`, `annotations.ts`, `documents.ts` (folders, lines of versions, History), `trash.ts`, `work.ts`,
`bringIn.ts`, `archives.ts`, `content.ts`; `lib/zip.ts`, `lib/ooxml-read.ts` in `worktrail-office`.

Done when: `file …`, `doc …` (without `make`, `mail`, `version changes`), `annotate`, `trash …`, `work …` pass their
tests; the trash rules (nothing erased except `trash delete` / `empty --confirm`) have tests in the core.

**Done 2026-12-12.** Ported: `trash.ts`, `files.ts`, `annotations.ts`, `work.ts`, `bringIn.ts`, `documents.ts`
(without `makeDocument`, `newDocument`, which write Office files: phase 4), `archives.ts`, `content.ts`, and
`lib/zip.ts`, `lib/ooxml-read.ts` in the new crate `worktrail-office`. 33 more commands (63 in all). The gate is the side-by-side check, as in phase 1.

## Phase 3 — mail

Upstream: `emails.ts`, `disclaimers.ts`, `mailFolders.ts`, `mailboxFolder.ts`, `attachmentReview.ts`,
`outgoing.ts`; the `Mail` port, with the stand-in mailbox of the tests as one implementation.

Done when: `email …`, `attachment …`, `mailbox …`, `mail …`, `doc mail` pass against the stand-in; the three
exceptions to "the tool never changes the mailbox" and the sending rule (`--confirm`, `--hash`, only a draft of that
node) have tests in the core. No real mailbox is touched in this phase.

Done 2026-12-12: 38 more commands (101 in all). The `Mail` port is in the core; the new crate `worktrail-platform` runs the mail command as a program and passes a stopping signal on to it while a send waits. 251 mail commands run side by side against upstream's stand-in mailbox with the same answers, files and calls to the mailbox; the rules are in `crates/worktrail-core/tests/mail_rules.rs`, and `crates/worktrail/tests/send_cancel.rs` holds that stopping a send cancels it. Left out: `emailWebLink` (only `story export` uses it; phase 5).

## Phase 4 — making and reading documents

Upstream: `lib/ooxml-write.ts`, `lib/office-diagram.ts`, `lib/picture.ts`, `pictures.ts`, `render.ts`,
`pageText.ts`, `pagePictures.ts`, `versionChanges.ts`; the ports `Pdf`, `Svg`, `Renderer`.

Done when: `doc make`, `doc new`, `file render`, `file pictures`, `file show` (now also PDF, old Word and RTF),
`doc version changes` pass; a Word, an Excel and a PowerPoint file made by both programs from the same input are the
same, part by part; on macOS the text of a PDF's pages is the same as upstream's for a set of sample files.

**Done 2026-12-12**, but for one line that was wrong in this plan. Five more commands (106 in all): `doc make`,
`doc new`, `file render`, `file pictures`, `doc version changes`. The writers (`ooxml_write`, `office_diagram`,
`picture`, `js`) are in `worktrail-office`; the ports `Svg`, `Renderer`, `Pdf` are in the core and their
implementations (`Machine`) in `worktrail-platform`. Gates: the writers against vectors taken from upstream's built code (`tests/ooxml_vectors.rs`): 49 made files with the same parts as text (618 parts), 103 refusals with the same message, and 4,000 texts, 2,500 Markdown documents and 400 diagrams drawn from a seed, each compared by a sum; 772 commands side by side with upstream (146 steps of this phase, 125 of them calls of the five commands), 8 made files compared part by part, the text of the pages of four PDFs the same in the answers of `doc version changes` (two written by hand, two printed by macOS from Greek and English text), and 7 pictures of pages the same byte for byte; and five tests of the rules with
fakes (`tests/document_rules.rs`). The vectors found one difference the side-by-side check had not: a number of 17
digits was read one unit off by the JSON library, fixed by its `float_roundtrip` feature (no crate more).

- **`file show` "now also PDF, old Word and RTF" is not done and does not belong here.** Upstream's command refuses
  a PDF ("PDF files are not read by the CLI yet"); the wider reader is the assistant's (`agent/src/content.ts`).
  `file show` stays as upstream's command, which is what the side-by-side check holds. The wider reader moves to
  phase 8 (the assistant), or earlier if the user wants the command to read more than upstream's.
- **The ports are met with the programs upstream runs** (`qlmanage`, `osascript` with upstream's two scripts,
  `soffice`), not with PDFKit called directly and a Rust SVG renderer as section 6 of the design has it: that keeps
  the pictures and the text of a page what upstream gets, and adds no dependency. The direct calls are for the
  phases that bring Linux and Windows (7) and the Swift seam (9).
- **LibreOffice is not on this machine**: `file render` and the pictures of Word and PowerPoint files were checked
  against a stand-in that gives a sample PDF, never against LibreOffice itself.

## Phase 5 — workstreams, story, the rest of the command

Upstream: `lineage.ts`, `workstreams.ts`, `workstreamPage.ts`, `story.ts`, `storyPage.ts`, `meetings.ts`,
`decks.ts`, `skills.ts`, `prompts.ts`, `web.ts`, `settings.ts`, the rest of `search.ts`.

Done when: all 162 commands are in the table and upstream's whole test file passes against `worktrail`; the ids of
versions are the same as upstream's on the same tree (macOS).

**At this point the existing Swift app can be pointed at `worktrail` (section 8, S1).** That is the first use on
real data and the user's decision.

**Done 2026-12-12** (Worktree P-252, P-253). 56 more commands (162 in all): `config` (4), `assistant` (12),
`node claude`, `skill` (4), `prompt` (6), `meeting` (8), `search`, `check`, `deck` (3), `web` (2), `workstream`
(8), `story` (6). The gates: upstream's whole test file against `worktrail` (`test_scripts/upstream-tests.mjs`):
73 tests, 71 pass, none fails, 2 left out by name (one calls upstream's functions and is held by
`web_vectors.rs`; one reads upstream's SKILL.md: phase 8). The ids of versions: 92 seeded sets of files (799
versions) give upstream's ids, links with their ratios and page changes (`story_vectors.rs`), and side by side
on PDFs read by PDFKit (`parity.sh`: 943 compared commands, 164 of this phase; eight written pages the same to the
letter, with the arrows between the versions of a document). What the phase added to the design: the ports `Programs` and `Web`, the setting `WORKTRAIL_APP_NODE`.
Not done here and open: the real assistant cannot run `worktrail` before phase 8 (upstream's agent runs
`node <cli>`; checked with stand-ins only); no page was ever read over HTTPS (item 46 of the issues); nothing
ran on real data.

## Phase 6 — view logic

`worktrail-view` (section 5), with tests carried over from `WorktreeKitTests` and new ones for what was inside the
views. No window is needed for this phase.

### Done when (written 2026-12-12, before the code)

1. Every test of upstream's `WorktreeKitTests` (68) is in the table below as carried (with Swift's inputs and
   expected values), gone (with what holds it now) or left for a later phase.
2. Every decision in the list below is a function of `worktrail-view` with a test, or is marked as drawing only.
3. The typed models read what the real commands answer on a temporary tree, not only upstream's fixtures.
4. `worktrail-view` depends on the core and the contract only (`tests/layers.rs`); nothing in it starts a
   program, reads the process's environment or chooses where preferences are kept.
5. `cargo test`, `cargo clippy --all-targets` (0 warnings), `cargo audit`, upstream's tests and the side-by-side
   check still pass.

### The decisions to carry (from `app/Sources/worktree-app`)

| From | Decision | Where it goes |
|---|---|---|
| `AppModel` | the rows of the Project Explorer: hidden left out unless shown, History under its header, closed nodes (`visibleRows`); previous / next node; ← → on a row (`arrow`); `reveal`; `nodeID(path:)`; `family`, `canMove`, `move(by:)`, `moveRow` (a dragged row) and the order they ask for | `explorer` |
| `AppModel` | loading: settings error, no root, not initialised (the scan says where), the tree, the selection dropped when its node is gone, a node's ten parts each on its own (one that fails does not empty the others), an answer for a node the user left is not shown, emails newest first | `workspace` |
| `AppModel` | every change runs, then reads again, then tells the other windows; a failure is shown, never swallowed; changes of several nodes are grouped by node; the arguments of each command | `workspace` |
| `AppModel` | a synced folder waits for the user's yes (the tree's folder, project collections); adding several folders goes on after one fails; the launch flags | `workspace`, `places` |
| `AppModel` | the pages' requests (`answer(_:of:)`, `WorkstreamsTab.answer`, `StoryTab`): only what the command listed for the page (`files`, `versions`, `emails`, `streamIds`, `versionIds`), pictures only from the page's folder | `pages` |
| `AppModel` | `gatherStatus`; one mailbox run at a time; what could not be saved | `workspace` |
| `AppModel` | search (empty text clears), a hit opens its node and its tab; `showSource(of:)`; `revealEmail` (a hidden email turns Show Hidden on) | `workspace` |
| `AppModel` | `TrashRequest` (title and message), `ActiveSheet`, `DetailTab` (labels) | `sheets` |
| `AppModel` | paste: what the clipboard holds becomes files, then `file add` / `doc add --keep-both` | `workspace`, `paste` |
| `AppModel` | opening files, the Finder, cmux, links, the folder panels | drawing / the app: `workspace` answers what to open (`Open::File / Finder / Link`) and the app opens it; a link is given only when it is http(s) or mailto (`places::openable_link`) |
| `Desk` | windows by id, the parked last window, windows closed for good, a window that starts on a node, windows asked for by the assistant (`want` / `takeWanted`) | `desk` |
| `Desk` | one assistant: the window it is shown in, taken from the window before; Show Hidden one for the app; a change in one window is read by the others; a new root drops `--root` and starts the assistant over; settings saved | `desk` |
| `AssistantModel` | conversations by key, the one on screen, tasks in progress (longest first), health; the lines sent (`open`, `ask`, `abort`, `new`, `resume`, `transfer`, `forget`, `confirmed`, `view`, `selected`, `past`, `extracted`); every event handled; lines of an earlier start ignored; answers cut when the process stops | `assistant::talks` |
| `AssistantModel` | a confirmation: `once` (sending) never offers "Allow All", the web's own allowance, the buttons' roles (Return / Escape) | `assistant::talks` (`Confirmation::buttons`) |
| `AssistantModel` | the Activity log (at most 3000), the prompt history kept, the names of the tools in progress | `assistant::talks` |
| `AssistantModel` | starting the program, the catalog and the model test (they run the agent) | phase 8 (behind `Transport` / `Agent`) |
| tabs | sorting, folders, conversations, lines of versions, prompts, tools (they were in `WorktreeKit` already) | `models`, `threads` |
| tabs | layout, colours, menus, sheets' fields, hints | drawing only (phase 7) |

### The tests of `WorktreeKitTests` (68), one by one

Carried means: the Swift test's inputs and expected values, in a Rust test of the same name in snake case, in the
file named (all under `crates/worktrail-view/tests/`).

| Swift tests | State | Where |
|---|---|---|
| `markdownIsReadAsBlocks`, `codeIsSplitIntoCommentsStringsKeywordsAndNumbers`, `anEmailsTextIsSplitByDepthOfQuoting` | carried (3) | `markup.rs` |
| `anInvitationBecomesAMeetingAndItsTeamsBlockGoes`, `aForwardedAppointmentGivesWhenAndWhere`, `outlookLinksKeepTheirWordsAndOpenTheRealAddress` | carried (3) | `email_text.rs` |
| `thePartInViewOfALongLineIsBoundedAndWholeCharacters`, `aLongTextIsPreparedInPiecesAndCutOnlyWhenDrawnWhole`, `aLargeMarkdownIsParsedInReasonableTime`, `thePartInViewIsWidenedToWholeLines` | carried (4) | `text_content.rs` |
| `aPageGoesToTheAssistantWithItsNumberAndText`, `aSelectedConversationGoesWithItsKeys` | carried (2) | `document_view.rs` |
| `emailsAreGroupedIntoConversations`, `mailboxResultsAreGroupedIntoConversations`, `decodesAPeek`, `decodesDisclaimers`, `disclaimersAreGroupedByWhatTheySay`, `recordingsSortByTimeEitherWay`, `storyPageIsDecoded`, `documentsSortByNameOrByDateAndTime`, `aDocumentKnowsItsLineOfVersions`, `documentFoldersAreShownUnlessOneAboveIsClosed`, `attachmentsSortByTheChosenColumn`, `mailFoldersAreDecoded`, `collectAnswerIsDecoded`, `workstreamPageIsDecoded`, `attachmentReviewIsDecoded`, `decodesATree`, `hiddenNodesAndFilesAreDecoded`, `decodesASearchHit`, `formatsDatesOfBothShapes`, `theChangesOfAVersionAreDecodedAndWalkedInOrder`, `narrowsByEveryWordOfThePath`, `decodesWhatGatherWouldMove`, `thePromptsOfferedAreTheOnesInUseForTheNodeOrTheTree`, `theAssistantsToolsAreGroupedSearchedAndSwitched` | carried (24) | `models.rs` |
| `theAssistantsCatalogSaysWhatEachProviderNeeds`, `parsesTheAgentsEvents`, `aTaskIsPossiblyStuckAfterTwoMinutesOfSilenceUnlessItWaitsForTheUser`, `theAssistantNeedsItsPathAndGetsTheKeysOfTheEnvFile`, `readsTheHistoryOfANode`, `readsWhereTheConversationWent`, `historyItemsCarryTheirTimeAndTheStatusThen` | carried (7) | `assistant.rs` |
| `readsRichTextForTheAgentAndRefusesWhatItCannotRead` | carried in part: the two refusals; the reading of a real RTF file needs a reader (AppKit's in the Swift), which the port takes as a trait: one ignored test, for phase 8 | `assistant.rs` |
| `readsTheAgentsActivityEvents`, `theTokensOfARequestAreAnEntryOfTheActivityLog` | carried (2) | `activity.rs` |
| `walksBackAndForthAndReturnsToTheUnsentText`, `keepsOnlyTheNewestAndStopsWalkingOnSend` | carried (2) | `prompt_history.rs` |
| `aCopiedFileComesBeforeItsNameAndAPictureBeforeText`, `aPastedPictureOrTextBecomesAFileWithADatedName` | carried (2) | `paste.rs` |
| `aKeyIsReadAndWrittenBothWays`, `theDefaultsDoNotClashWithEachOtherOrWithTheFixedKeys`, `aKeyOfTheUsersIsCheckedKeptAndTakenBack` | carried (3) | `shortcuts.rs` |
| `remembersSetsAndFlagsPerKeyAndLeavesNothingForEmptyOnes` | carried (1) | `memory.rs` |
| `aSyncedFolderIsRecognised` | carried (1) | `pages.rs` (`places::sync_service`) |
| `parsesEnvFiles`, `aMissingSettingIsAnErrorThatNamesIt`, `pathsMustBeAbsoluteAndExist`, `theToolsEnvFileOverridesTheEnvironment`, `theChosenRootIsWrittenToTheEnvFileAndTheRestStays`, `settingsAreChangedAddedAndTakenOutAndCommentsStay` | gone (6): `AppConfig` is not ported. The settings are the core's (`config.rs`, `config show / set / unset / check`, held by upstream's own tests and the side-by-side check); that the window asks for a root when none is set and writes the chosen one through `config set` is `workspace.rs` (`without_a_folder_for_the_tree…`) | — |
| `readsAndChangesATreeThroughTheCLI`, `scansAFolderAndAdoptsWhatWasChosen`, `foldersFromElsewhereBecomeTopLevelNodes`, `anUpdateFindsANodeMovedInTheFinder`, `aReleasedNodeLeavesTheTreeAndComesBackTheSame` | gone (5): `WorktreeCLI` (a process and its JSON) is not ported. What they proved (the typed models read what the real commands answer, and the tree changes) is `workspace.rs` and `desk.rs` on a temporary tree, with the commands run in process; the commands themselves are held by the side-by-side check | `workspace.rs`, `desk.rs` |
| `aCLIErrorKeepsItsKindAndMessage`, `progressLinesAreToldAndTheRestIsKept` | gone as tests of a process's output (2); the same two facts at the door the view uses | `workspace.rs` (`a_commands_error_keeps_its_kind_and_its_steps_are_told`) |

54 carried whole, 1 in part, 13 gone with what holds them now. Beside them: tests of our own in the same files
(edge cases checked against the Swift code), `models_measured.rs` (what Foundation was measured to give: the
order of names on 607 pairs, dates, sizes), and the tests of what was inside the views: `explorer.rs`, `pages.rs`,
`sheets.rs`, `talks.rs`, `workspace.rs`, `desk.rs`, `split_memory.rs`.

### Done 2026-12-12 (Worktree P-254)

`crates/worktrail-view`: about 11,900 lines, 173 tests (3 ignored, each with its reason). The five criteria:

1. The table above.
2. Every row of "The decisions to carry" is code with a test: `explorer.rs` (6 tests), `pages.rs` (8),
   `sheets.rs` (3), `talks.rs` (10), `workspace.rs` (14), `desk.rs` (7).
3. `workspace.rs` and `desk.rs` run the real commands in process on temporary trees (with upstream's stand-in
   mailbox and a meetings folder made for the test) and read their answers with the typed models: `tree`, `scan`,
   `refresh`, `node show`, `note show`, `file list`, `doc list`, `doc folder list`, `doc version changes`,
   `email list`, `attachment list`, `email folder list`, `email search`, `email peek`, `email folders`,
   `email disclaimers`, `email gather`, `email collect`, `meeting list`, `meeting available`, `search`,
   `prompt list`, `story page`, `story export`, `workstream page`. Every other typed answer is read from
   upstream's fixtures only (`attachment review`, `assistant tools`, the assistant's catalog among them) or, where
   upstream had no fixture, not in a test at all (`workstream pictures`, `file render`, `doc mail`, `meeting open /
   move`, `node claude`: they open or start something, and stay behind the application).
4. `layers.rs`: `worktrail-view` depends on the core and the contract only, and none of its sources reads the
   environment, the clock or starts a program (those are given: `Commands`, `Store`, `Agent`, `Clock`).
5. The gates passed again after the last change (numbers in `Issues - Pending Items.md`, Completed).

**What changed against the design, and why** (design sections 3.3 and 5 are corrected):

- The view logic does not call typed operations. It calls commands by their words through its own trait
  `Commands` (arguments in, JSON out) and reads the JSON with typed models ported from `Models.swift`. Reason: the
  JSON of the 162 commands is what the side-by-side check proves, command by command; typed operations would have
  been a second door with no such proof, and the contract's types cover 63 commands only. For this the command
  line became a library too (`worktrail::Engine`): an application runs a command in process, through the same
  table, with no process and no text to parse on the way. The view crate never names the `worktrail` crate; the
  adapter from `Engine` to `Commands` belongs to the application (phase 7; the tests have one in
  `tests/common/mod.rs`).
- So `Models.swift` is not gone, as section 5 said: it is `worktrail-view::models`.
- "Changes are announced" (`Change`) is not built: every change reads again and tells the other windows, as
  upstream.
- Timers are the application's: the view logic has `send_view` (after the 0.4 s of quiet), `tick` (health, every
  5 s) and `refresh_soon` (changes that come together), and the application calls them.
- New against upstream: `Workspace::open_link` gives a link to the application to open only when it is http(s)
  or mailto (upstream opens any address: Worktree BUG-048). The guard is at that one place: `email_text` still
  returns unwrapped links of any scheme, as upstream, so the application must open links through `open_link`
  and nowhere else (a rule for phase 7).

Left for later phases: the program behind `Agent` / `Transport` (starting the assistant, the catalog, the model
test) and a reader of RTF and old Word files: phase 8. Everything drawn: phase 7.

## Phase 7 — the GPUI app

In upstream's own order of value: the Project Explorer and a node's tabs (Emails, Attachments, Documents, Files,
Meetings, Notes) for reading; the document viewer (text, Markdown, PDF with the page in view, pictures); the
actions and their confirmations (each answering to Return and Escape); the sheets; the two pages (workstreams,
Project Narrative) in a web view with no network; settings, hot keys, several windows.

Before it starts: the three checks that can change the plan — an embedded page with the network blocked and the
bridge working; a PDF shown with its page known; text input with Greek — each on macOS and on Linux.

Done when: a checklist of every screen and action of the Swift app is ticked against the GPUI app on a scratch tree.

### The three checks (2026-12-12, Worktree P-255)

Run on macOS 27.2.1 (arm64) in scratch crates before anything entered a manifest. The programs, the hostile pages
and the audit's output are in [`../reference/phase7-checks/`](../reference/phase7-checks/). **None was run on Linux:
there is no Linux machine here. All three stay open there**, and the page view refuses to show a page on a system
where its guards were not checked.

| Check | Result on macOS | Not covered |
|---|---|---|
| Text input with Greek | **Passed.** `gpui-kit` 0.13.0 builds without Xcode's Metal Toolchain (it turns `runtime_shaders` on itself); Greek labels, a button and a placeholder are drawn; Greek typed through key events arrives in the `Input` and in its value | Dead keys of a real Greek keyboard layout (the tonos typed before the vowel); an input method |
| An embedded page, the network blocked, the bridge working | **Passed, with five guards together**; no one of them is enough. Against a listener on the loopback (TCP and UDP) and a page that tries 22 ways out (fetch, XHR, beacon, WebSocket, EventSource, images, scripts, styles, fonts, frames, media, forms, a new window, a move to another address, a refresh, WebRTC, preconnect / dns-prefetch / prefetch, a file outside its folder): the content security policy on the application's own protocol stopped every HTTP load; the navigation handler and the new-window handler refused the rest; **two things still went out with those alone**: a bare TCP connection opened by `<link rel=preconnect>`, closed by WebKit's content rule list, and WebRTC's STUN over UDP (also from a `srcdoc` frame), closed only by switching the engine's peer connections off. The bridge works both ways under a name of the application's own (`window.worktrailBridge`), which the pages get when they are served | DNS lookups could not be measured. The switch for peer connections is a private one of WebKit (`_setPeerConnectionEnabled:`): when a system has none, the page is not shown |
| A PDF shown with its page known | **Passed.** The pages are pictures (`file pictures`, PDFKit behind the core's port) in a scrolled list; the page that holds the middle of what is seen was followed through real wheel events (1 → 2 → 3 → 4 → 3) | No text selection in a PDF and nothing of its text: the Swift app tells the assistant the text of the page in view |

What the checks changed in the plan: the stack is `gpui-kit` on `gpui-pre` 0.3.16 (a republication of GPUI), not
`gpui` 0.3.0 directly; pages use `gpui-webview` (wry) on macOS too, not GPUI's `NativeView`; a PDF is shown as page
pictures on every system, so no PDF library enters the application (design 7.1).

### The checklist

[`../reference/phase7-checklist.md`](../reference/phase7-checklist.md): 701 rows read from the Swift app, one for
every screen and action, with a last column for the GPUI app (seen running / tested / compiled / part / empty).
Phase 7 is done when that column is full on macOS. By the user's decision (Worktree OTH-101, 2026-12-13) the same
check on Linux comes after it, as its own step before phase 8: the three checks of phase 7 on Linux (the page view's
guards first: until they pass there, no page is shown on Linux), then the checklist.

### State on 2026-12-13 (Worktree P-256, P-260; REQ-225, REQ-227): every row has a state, not done

Added since the state below: the rows of Files, Documents, Emails, Attachments and Meetings (several chosen, the keys
of a list, dragging, folders of the user's, conversations, History, the order, what is remembered across starts);
the sheets of mail folders and of disclaimers; the Add Emails window and what the windows know of one another
(`owned.rs`); the assistant's pane in the side panel and in its own window, against a stand-in program; the two
pages' top lines, their addresses after `#` and the requests of the page of workstreams; the viewer's HTML page and
source and the pages of Word and PowerPoint files; an email's meeting card, links and folded quotes; the lists in
panes that are dragged and kept; the settings' path chooser. 84 window tests; the live passes were on a scratch tree
with the stand-in mailbox, in a cleared environment.

What keeps the phase open: the differences from the Swift app listed at the end of the checklist ("Differences to
decide"), which are the user's to accept or refuse; the rows only compiled (acts that start another program, the
system's panels, and items of menus that repeat a tested act); the keyboard while a page is on screen (Worktree
BUG-063); Linux.

### State on 2026-12-12 (Worktree P-255): begun, not done

`apps/gpui` (crate `worktrail-gpui`, program `worktrail-app`; a Cargo workspace of its own, so that its 956 crates
stay out of the command line's lock of 128): the `Engine` → `Commands` adapter in process; a main window with the
Project Explorer (rows, History rows, open and close, ↑ ↓ ← →, hidden and archived dimmed), the node's header and
its nine tabs as lists for reading (Notes with a field to add one, Files, Documents, Meetings, Emails, Attachments,
References), a viewer beside the list (text, Markdown as blocks, pictures, a PDF as pages with "Page n of N"), the
two pages in the guarded page view with their bridge (the narrative's requests through `Workspace::answer_story`),
one confirmation (a node to the trash; also the synced-folder question) answering to Return and Escape, the two
start screens, a second window (⌘N). **55 of 701 rows** have anything in the checklist's column, most of them
"part". 9 tests of the window without a screen (`apps/gpui/tests/shell.rs`): the Explorer and a click, the arrow
keys, the question before a removal with Escape and Return, the same when a text field had the keys, a document
shown, two rows of one title, the screen with no folder set (and the mode of the tool's folder), what the page
view serves and where it may go.

The application's own page view was then run against the two hostile pages of the checks
(`apps/gpui/examples/page_check.rs`, a listener on the loopback for TCP and UDP): nothing reached the listener,
and the bridge answered. The logs are `page-view-hostile-2026-12-12.txt` and `page-view-frame-webrtc-2026-12-12.txt`
in `docs/reference/phase7-checks/`. macOS only.

Seen running (macOS, a scratch tree with Greek names, the stand-in mail command, no assistant): the Explorer, a
node's header and tabs, Notes, Documents, a Markdown document, a PDF's first page with its counter, the question
before a removal and Escape (Return in the tests only), the Project Narrative (hostile text in a chapter shown as text) with its language
switch reaching the preferences through the bridge, the workstreams' page, and the page stepping aside under a
question, going away with its tab, and giving its place to another node's page. Compiled and never run: the
second window (⌘N), ← and →, the synced-folder question, the two buttons of "not a tree yet", pictures, plain
text and code files, the email the narrative asks for.

Not there: every sheet; every context menu and menu bar beyond New Window and Quit; the header's fields (kind,
status, tags, mail menu); the tabs' own buttons; folders, History and versions of documents; the emails' reading
pane, conversations and folders; meetings' actions; search; the assistant's panel (phase 8 gives it a program);
Settings; the hot key map (`worktrail-view`'s `shortcuts` is not wired: the keys are fixed); what a window
remembers of its panes and size; the timers `send_view` and `tick`; drag and drop; the clipboard.

### Second slice (2026-12-12, Worktree P-255 of 20:17, REQ-209)

Added: the menu of a node in the Explorer (new node inside, rename, move, up and down, a new window on it, the
Finder, update from its folders, History and back, hide and show again, the trash); Return in the Explorer
renames; buttons for a new node, a new collection and a refresh; the sheets as forms in front of the window
(`forms.rs`: new node, rename, move with a list of nodes and a filter, add a reference, a note on a file /
document / email / attachment, what an update from the folders found), each doing its work on Return and closing
on Escape whatever field has the keys; the header's kind, status and tags; the search with its results in the
Explorer's place; a menu on the rows of Files, Documents, Emails and Attachments (open, the Finder, note, hide,
document or not, History, the trash through the model's question). **115 of 701 rows** now. 17 tests.

Found by the review of this slice and corrected, each with a test: one Return in a sheet did its work twice (the
field and the window both heard it; the second "new node" failed with "already exists", which no test saw because
none looked at the model's message: every test step now fails on one); the arrows and Return typed in the search
field moved the selection and opened the rename sheet (they now act only when the list itself has the keys); a
note of several lines would have lost its lines in a one-line field (it has a field of several lines: Return a
new line, ⌘Return keeps it).

Seen running: a node's menu opened by a right click, the rename sheet with the name selected, the new-node sheet, and the header's kind, status and tags of a node. Everything
else of this slice is held by tests that ask the window for the menu's action directly (a test cannot open a
menu drawn over the window by a right click) or by the form's buttons and keys; "Move Down", a new window on a
node, the Finder, the update from folders and the menus of files, emails and attachments are compiled only.

### Third slice (2026-12-12, Worktree P-255 of 20:32, REQ-210)

Corrected from the second slice: a menu item names its row by what the row is (a file's path, an email's key, a
recording's folder, a node's id), not by its place in the list; the node's side has keys of its own, so Return
after a click there, or after a question or a sheet, renames nothing (the keys go back where they were); the rows
of Meetings and References have a menu (the transcript, the Finder, remove the link; go to the node, remove the
reference). Added: an email's card above its text (from, to, cc, when, invitation and hidden marks, the user's
note, its attachments as buttons that show the file, Open in Outlook, the Finder, note, hide or show again, the
trash). The tests' bench has the stand-in mail command (`test_scripts/fake-mail.cjs`), so the window's tests need Node on
the `PATH`, which they pass to the commands. An email and a recording are named by node and key (one message can
be saved in two nodes); the card stands only above its own email's text and goes with it. **125 of 701 rows**
now. 20 tests.

Seen running: an email with its card (note, two attachments, the buttons). Not seen: the menus of meetings and
references, the card's buttons at work (tested: attachment, hide, trash with Escape).

### Fourth slice (2026-12-12, Worktree P-255 of 20:44, REQ-211)

What is done with files and documents. Files: a bar (New Folder…, Refresh, Folder), and in a row's menu a new
name, a new folder inside a folder, and the trash after a question. Documents: a bar (Word…, Excel…,
PowerPoint…, New Folder…, Folder), the folders of documents as rows with what is in each under it (new folder
inside, rename, remove after a question), a document's new name (its extension stays), "Not a Document" for an
attachment, and a History row with its count that opens on a click. The names are asked in the same form as the
model's sheets (`Local` in `forms.rs`: the model has no sheet for them, the Swift app asks in alerts) and the two
questions are the window's own (`Question::Files`, `Question::Folder`); all answer to Return and Escape. Every
row's menu now says what it will do ("Hide" or "Show Again", "Add Note…" or "Edit Note…"), and "Remove the Link"
is left out while the node holds the recording. A name the model refuses (one that is taken) leaves the form
open with the reason in it, and the corrected name is then taken; a file or document that left its list is not
left standing in the viewer. **152 of 701 rows** now. 22 tests.

Seen running: the Documents tab with its bar and a folder row, a document's menu, the rename sheet with the name
without its extension. The rest of this slice is tested through the buttons, the keys and the menus' actions.

### Fifth slice (2026-12-12, Worktree P-255 of 20:50, REQ-212)

The hot keys. Every operation of `ShortcutAction` has the key the user gave it or its default (`keys.rs`): bound
in the main windows, shown beside its item in the menu bar (one menu for each group of operations), and changed
on the Hot Keys page of a Settings window (`settings.rs`, ⌘,): a search, a recorder for each operation (Escape
alone gives up; a key without ⌘ or ⌃, or one another operation or the system has, is refused in red), "No Key",
"Default" and "Restore All Defaults", and the fixed keys. Only the changes are kept, in the application's
preferences (`shortcuts.custom`), as in the Swift app. A key taken from an operation is bound to nothing (a
binding cannot be taken back). 28 of the 47 operations do something in this build; the others (the assistant's,
the Project Explorer's show and hide, opening a tree folder, adding folders, cmux, Claude Code, sub-nodes,
project settings, a note, emails, a meeting) are in the menus and on the page and do nothing yet. The other
four pages of Settings say they are not built. **186 of 701 rows** now. 24 tests.

Seen running: the Settings window opened with ⌘, on its Hot Keys page, the menu bar's menus by name, and ⌘N in
the main window opening the new-node sheet. By hand on the page: Rename was given ⌃⌥J (the menu bar's item
showed it), put back to its default with "Default", and left with "No Key" (the menu item then showed no key,
the preferences held `rename: none`, and its old key did nothing in the main window). "New Window" from the menu
with Settings in front opened a main window (the application answers it when no main window has the keys).

### Sixth slice (2026-12-12, Worktree P-255 of 21:14, REQ-213)

The General page of Settings. It is drawn from what the tool reports (`config show`): every setting with what it
is, whether it is set and from where (the shell, the tool's file, the folder's file), a field (Return or Save
keeps it through `config set`), and Unset (`config unset`) for one the tool's file holds. The application never
writes the `.env` itself. A secret (the web's key) is written in a masked field, goes to the command on its
input and is never read back. A tree folder that a cloud service syncs waits for the user's yes (Return) or no
(Escape) before it is saved. A setting the shell gives says so; a value saved here holds over it (the tool's
file is above the shell). After a save every window reads everything again (`Desk::settings_changed`; a new
tree folder through `root_changed`, unless the application was started with `--root`). What is written in
another field and not saved stays through a save. The settings of the Models
and Tools pages are left to those pages. "Check the Settings" runs `config check`, which looks for each folder
and program and asks the mail command whether it is signed in: only on its button, never on opening the page
(the first build of the page ran it on opening; seen in the isolated run against the stand-in and corrected, with
a test). **204 of 701 rows** now. 25 tests.

Seen running, isolated, in the corrected build: the page opened with no finding and no call of the mail command;
"Check the Settings" showed the stand-in's sign-in finding in red and its count; a value written and saved with
Return (set, from the tool's file, with Unset), taken away with Unset; the page scrolled; a made-up key written in
the secret's field showed as dots, was saved (file mode 600) and the field came back empty with "Kept; never
shown". The synced folder's question is tested only.

Not as the design wants, and to move: what the page decides (a secret on the command's input, the synced
folder's question, which settings belong to other pages) is in `apps/gpui/src/settings.rs`, not in
`worktrail-view`, so it is tested only through a window and would not reach the Swift seam. A save starts the
assistant again without asking, also while an answer is in progress.

Unlike the Swift app: one kind of row for every setting, in the tool's order, under their variable names (no
sections, no status icons, no "Choose…" for a folder, no picker for the terminal, no "Found on this Mac").

### Seventh slice (2026-12-12, Worktree P-255 of 21:23, REQ-214)

The Prompts page of Settings: the editor of the user's prompts at the application's level (`prompts.rs`,
`PromptsEditor`; it takes a node too, for the project settings sheet that is not built yet). It reads and changes
them through the settings model of the desk (`Workspace::prompts`, `change_prompts`, which also tells the
assistant's panels): "New Prompt…" and "Edit…" open a form in the page (title, name, shown in project
collections / in projects, a text of several lines that goes to the command on its input; Return in a one-line
field and ⌘Return save, Escape gives up, a refusal is said in the form), "Remove…" asks in the page (Return
removes, Escape keeps), and a built-in prompt or one from above is switched off and on for the level.
**212 of 701 rows** now. 26 tests.

Seen running, isolated: the page with the built-in prompts; a prompt written by hand (title, name, two lines of
text) and saved with ⌘Return, listed with where it is shown; a built-in one switched off; the question about
removing, answered with Return. Changing a prompt and the refusals are tested only.

Unlike the Swift app: the form and the question stand in the page (no sheet, no dialog); "In use" is a button,
not a switch; Return in the text is a new line, so saving from there is ⌘Return.

### Eighth slice (2026-12-12, Worktree P-255 of 21:57, REQ-215)

The settings of a project and of a project collection: the sheet of `ActiveSheet::ProjectSettings` (the hot key
⇧⌘, and the row's menu, named by what the node is) shows the node's folder, the prompts editor at the node's
level (its own prompts, and those from above switched off and on for it; a project collection's say where they
are shown, a project's do not), a link that opens the application's Settings, and "Done". Return and Escape in
the sheet are first the editor's when its form or its question is open (`took_return`, `took_escape`), so a
Return that saves or removes a prompt does not close the sheet. Also from the review of the seventh slice: a
command of the editor closes only what started it (switching a prompt in the list no longer throws an open form
away), a second click while a change is on its way does nothing, and the Prompts page reads the prompts again
when it is shown. **215 of 701 rows** now. 27 tests.

Seen running, isolated: the sheet of a project opened with ⇧⌘, (its folder, its prompts, those from above),
closed with Escape straight after opening, the form open inside it (it fits the editor's box) and given up with
Escape with the sheet staying, and the link opening the Settings window. Adding and removing a prompt of a node,
Return for "Done", and the sheet of a project collection are tested only. (The first build of the sheet gave
the keys to a field it does not draw, so Escape and Return straight after opening did nothing; found by the
review, corrected by giving the editor the keys, with a test.)

### Ninth slice (2026-12-12, Worktree P-255 of 22:53, REQ-216)

The Tools page of Settings (`tools.rs`, `ToolSettings`): the assistant's own list of its tools (`assistant
tools`, through the settings model of the desk), by group, each with an "On" / "Off" button, whether it changes
anything or only reads, and the first sentence of what it does; a search; "All On" / "All Off" for a group and
"All On" for all; how many are on. A switch is the page's until "Save" (also Return), which runs `assistant
disable / enable` (`Workspace::switch_tools`: the one line `WORKTRAIL_AGENT_TOOLS_OFF` of the tool's file) and
starts the assistant again; "Revert" goes back to what is saved. When answers are being written, Save asks
first, in the page. When the tools cannot be listed the page says why, with "Try Again".
`test_scripts/fake-agent.cjs` is a stand-in for the assistant's program for these tests: it answers `tools` with
four made-up tools and nothing else. **224 of 701 rows** now. 29 tests.

Seen running, isolated, against the stand-in: the page with its groups and tools, one tool switched off ("Not
saved yet", nothing in the file), then saved (the line in the file, "Saved."). The search, the groups' buttons,
Revert, Return (also straight after coming back from another page, and not from the search field, where it
saves nothing) and the refusal are tested only. The question before saving is tested for its keys by a test that
puts it up itself (Return saves, Escape does not, switching back to what is saved takes it away); that "Save"
puts it up while answers are being written is compiled only, since no test has an answer in progress, and it was
not seen by hand. That the assistant starts again after a save was not observed either. The page takes the keys
when it is shown, and a switch while a save is on its way does nothing.

### Seventeenth slice (2026-12-13, Worktree P-255 of 01:26, REQ-224)

A node's folder in the mailbox (`email inbox --set / --clear / --open`, `email folders`, `email checked`). Three
buttons in the node's header: "Mailbox Folder…" (with the folder's name once one is set), "Show in M365Mail"
(only when one is set) and "Mark Mail Updated" (which then shows the date). The sheet "Mailbox folder of this
node": the mailbox's folders read in the background, a filter by words of the path (Return picks the only
match, the next Return chooses it), "Choose", and "Now: …" with "Clear" when the node has one. Nothing in the
mailbox changes: the folder is a setting of the node. **301 of 701 rows** now. 48 tests.

Found on the way (Worktree BUG-055): a sheet with only a filter (this one, and likely the one that links meetings since
the fourteenth slice) opened with the keys in the sheet itself, so typing did not reach the filter. Fixed; the
tests of both sheets now type without a click.

Seen running, isolated, against the stand-in mailbox: the three buttons, the sheet with the folders as a tree,
typing at once into the filter and the list narrowed, Return picking the only match and Return choosing it, the
folder's name and "Show in M365Mail" in the header, and the date after "Mark Mail Updated". Tested: the filter without accents, Return picking and
choosing, the header's name, the stand-in asked to open the folder, another folder by a click, Clear, and the
date; a mailbox that cannot be read is said in the sheet, where Return does nothing and Escape closes. Compiled
only: the counts beside a folder and the tool's refusal in the sheet (the tool refuses no folder that is listed). The Swift
app has these in a Mail menu, with "Move the Node's Emails Here…" and "Save the Folder's New Emails…", which
are not built.

### Sixteenth slice (2026-12-13, Worktree P-255 of 01:21, REQ-223)

The review of older attachments (`attachment review`, answered through `attachment archive` and `attachment
keep`): "Review Old Versions (n)…" in the Attachments tab, there only when the tool proposes any, and its sheet
"Move n older attachment(s) to History?": the proposals under the attachment that is current, a tick each (the
tool's strong ones ticked to begin with), Tick All / Tick None, "Do not propose the ones I leave unticked again",
and "Move to History" / "Done" with Return (nothing ticked and nothing settled does nothing). **290 of 701
rows** now. 46 tests.

Seen running, isolated, on made-up emails of the stand-in mail command: the button with its count, the sheet with
two groups, one unticked, Return, the attachment shown as in History and the button with one left. Tested: the
ticks, the title and button that follow them, one to History and the other recorded as current (not proposed
again); a weak proposal (a similar name with another version ending) starts unticked, Tick All, and "Done"
with only the settling tick, which moves nothing and leaves nothing proposed. Compiled only: a click on a name
opens the file. Not run: the review with the nodes inside shown.

### Fifteenth slice (2026-12-13, Worktree P-255 of 01:14, REQ-222)

The sheet "Send documents by email" (`doc mail`: a draft in the mailbox with the documents attached, opened in
M365Mail to finish and send there; nothing is sent from here, as upstream's rule says). The node's documents with
a tick each, "To" (addresses or names, split at commas, semicolons and new lines), "Subject", and "Create Email"
(Return; with nothing ticked it does nothing). It opens from "Send by Email…" in the Documents tab's line of
buttons (nothing ticked) and from a document's menu (that document ticked). **282 of 701 rows** now. 44 tests.

Seen running, isolated, against the stand-in mail command only: the button, the sheet, a document ticked, a
made-up address, Return, and the draft the stand-in got (the address, the document, the subject from its name).
Two documents, two addresses and a subject are tested, and, with the nodes inside shown, a document of a node
inside sent together with the node's own (the tool takes a document of the node or of a node under it). The
draft is opened by the tool through the mail command (`open draft`), so the stand-in got that too and nothing
else was started. The real mail command and M365Mail were never run.

### Fourteenth slice (2026-12-13, Worktree P-255 of 01:08, REQ-221)

What a comparison with the folders found, and what the folders sheet lacked. The sheet after "Update From Its
Folders" now has the Swift app's title ("“<node>” was compared with its folders" / "The tree was compared…"),
"Nothing changed: the tree matches the folders." or its four sections with their counts and notes (Back in the
tree, Now folders of the tree, Titles that follow a renamed folder, New folders that are not nodes), the line
"n folder(s) here are not nodes, m of them new", "Choose Among Its Folders…" (the folders sheet of that node, or
of the tree) and only "Done". The folders sheet got a row's menu (Mark Its Subfolders as Folders / Projects /
Topics, Clear Its Subfolders; subfolders not read yet are read first), its own "Add Project Collections From
Disk…" for the whole tree, and it reads its list again when the tool refused a part of what was decided.
**278 of 701 rows** now. 43 tests.

Two defects of earlier slices found and corrected: Return and Escape did nothing in a sheet that draws no field
(the comparison's sheet since the first slices, and every sheet not built yet), because the keys were put in a
field that is not drawn; such a sheet now holds the keys itself (`Form::keys`). And the comparison's sheet said
"no longer a node (the folder stays)" for the folders that are simply not nodes.

Seen running, isolated: the comparison of a project collection with a folder made outside (the section, the
line, the button) and Return closing it. The row's menu opened by a right-click and "Mark Its Subfolders as Topics" chosen
from it (the two subfolders ticked as topics), and the sheet's own button for project collections. The rereading
after a refusal is tested (a ticked folder removed outside before Return: the sheet stays, says why, and lists
what is there). The three other sections of the comparison are compiled only. A third correction: with no node
chosen the comparison's key did nothing; it now compares the whole tree, as the Swift app does. A sheet holds
the keys itself only when it draws no field (a click beside a field leaves the keys in the field: tested).

### Thirteenth slice (2026-12-13, Worktree P-255 of 00:58, REQ-220)

The sheet "Which folders are in the tree" (and "Which folders inside “<node>” are in the tree"). What it decides
is a new module of the view crate, `worktrail_view::folders` (`ScanModel`, a port of the Swift app's, with three
tests of its own: a ticked folder becomes a project and the folders above it folders of the tree, an unticked
node takes the nodes and marks under it and only the top one is released, a folder read later is grafted under
its path). The drawing is `apps/gpui/src/adopt.rs` (`FoldersSheet`): the folder's path, a chevron that opens a
folder (deeper levels are read then, away from the window's thread), a tick, the kind of a ticked folder, what
each row says, "Mark all at the top as" Folders / Projects / Topics and "Clear Everything", the summary, and
"Add to Tree" / "Apply" (Return; `Workspace::apply_folders`). Three more operations answer with it (38 of the
47): "Add Existing Folders…", "Add Folders Inside…" and "Add Project Collections From Disk…" (the folder chooser,
then the question "Some of these folders are synced" when one is, then the sheet). Tested besides, by what the folder
chooser does with its folders (the panel itself cannot be driven): a folder that holds no tree offers its folders
and becomes a tree by the sheet; an empty one says so and the window then offers to make a tree there; a project
collection from disk is added, shown with its folder, and leaves through the sheet while its folder stays; a
synced one asks first (Escape adds nothing, Return adds); a folder five levels down is read when opened and
added under its own path. **272 of 701 rows** now. 41 tests of the window; the view crate's 173 pass.

Seen running, isolated: the sheet on the scratch tree, a folder opened, its subfolder ticked ("Becomes a folder
of the tree" above it, the kinds, the summary), Return, and the two new nodes in the Project Explorer. Tested
besides: the kind changed, the folders inside one node, a node unticked ("Apply") and that its folder stays,
Escape. Compiled only: the system's folder panel itself.

Unlike the Swift app: the marks for all are buttons, not a menu; a row has no menu of its own ("Mark Its
Subfolders as…", "Clear Its Subfolders"); the sheet has no "Add Project Collections From Disk…" button of its
own (the File menu has it); "Choose Among Its Folders…" of the Updated sheet is not there.

### Twelfth slice (2026-12-13, Worktree P-255 of 00:53, REQ-219)

Four more operations answer (35 of the 47 now): "Show / Hide Project Explorer" (⌘B; the node takes the whole
window; kept in the preferences as `view.explorer.hidden`, for every window, read when a window opens), "Open
Tree Folder…" (the folder chooser of the first start, with its question for a synced folder), "Add Note" by its
key (⌘Return while the Notes tab is shown: what is written is added and the field emptied; nothing when empty),
and "Open Claude Code Here" (`node claude` for the selected node). The Project Explorer is
away only while a node is shown (with none it is drawn whatever was kept, so the window always has something that
holds the keys); the keys are never left in a list that is not drawn, and the search's key brings the Explorer
back. Tested: a start with the flag kept, a sheet and a question closed with Escape while it is away, and that
another tree folder replaces what the window shows (what the chooser does with the folder; the panel itself
cannot be driven). **252 of 701 rows** now. 37 tests.

Seen running, isolated: the Project Explorer put away and brought back, and a start after it was left away. The note's key, the kept flag and Claude
Code's refusal when its settings are missing are tested only; "Open Tree Folder…" is compiled only (a system
panel), and Claude Code was never started (it opens a terminal on the user's machine).

Still doing nothing: Add Project Collections From Disk, Add Folders Inside, Add Existing Folders (they end in the
sheet that adopts folders, which is not built), Open in cmux (the window's model has no command for it), Add
Emails, and the seven of the assistant.

### Eleventh slice (2026-12-12, Worktree P-255 of 23:32, REQ-218)

Linking meetings, and the nodes inside. The sheet "Link meetings to this node" (`forms.rs`, `Linking`): untype's
recordings read away from the window's thread (`meeting available`), a field that finds by name, folder or date,
"Not linked anywhere" and "Also move the recording(s) into this node's folder" (both remembered in the
preferences, under the Swift app's keys `view.meetings.unlinkedOnly` and `view.meetings.move`), newest or oldest
first, any number chosen by a click, one note for all, and "Link" / "Link N" / "Link and Move" (Return; with
nothing chosen it does nothing). It is opened from the Meetings tab's new line of buttons ("Link Meeting…",
"Refresh") and from the Node menu (`Op::LinkMeeting`). "Include nodes inside" (`Op::IncludeSubnodes`, ⌥⌘I, and a
tick on a line under the tabs for Documents, Meetings, Emails and Attachments of a node that has nodes inside).
A recording that is
linked to the node already says so and cannot be chosen; a chosen one that the search or the tick leaves out of
the list is still linked, and the sheet says how many are not shown; after a linking that stopped part-way the
list is read again and what got linked is no longer chosen (compiled only). With the nodes inside, a row's
action changes the node the row is of, not the selected one (tested for a document, an email and an attachment
of the same name in both); a row does not say which node it is of (the Swift app names it). 31 of the 47
operations do something now. **249 of 701 rows** now. 34 tests.

Seen running, isolated, with two made-up recordings: the tab's line and the tick, the sheet with its list, two
recordings chosen ("Link 2"), Return, and the two rows in the tab with the mark in the Project Explorer. The
search, "Not linked anywhere", the note, moving a recording and what is remembered are tested only; the order
button, "Reading…" and "Cannot read the meetings" are compiled only.

Unlike the Swift app: the tab itself has no order button, the sheet's order is not remembered, and the rows of
the sheet are chosen by clicks only (no keyboard movement in the list).

### Tenth slice (2026-12-12, Worktree P-255 of 23:22, REQ-217)

The Models page of Settings (`models.rs`, `ModelSettings`), the last of its pages: the assistant's providers in
their three groups with a dot for the state of each and a mark on the one in use; a provider's fields from the
catalog (saved through `config set`, a secret on the command's input; Return in a field or "Save"; an empty field
is left as it is kept), its problem with "Ask Again", its models to pick from, "Try It" (the model's one word and
the time, or its refusal) and "Use for the Assistant". For this the application's assistant is no longer a stub
for the settings: `CommandAgent` (`start.rs`) answers the catalog, a model's test, the choice and its saving
through the tool's `assistant providers / test / use` and `config show`; its program for conversations is still
phase 8 and nothing is started. `test_scripts/fake-agent.cjs` answers `catalog` and `test` too, with four
made-up providers (one gets its models when its key is in the settings). **234 of 701 rows** now. 31 tests.

Seen running, isolated, against the stand-in: the page with the providers and a provider's problem; a made-up key
written and saved with Return (the provider turned to set up and got its models, the field came back empty); a
model picked, tried ("pong (12 ms)") and made the assistant's (the marks, "The assistant uses this model", the two
lines in the settings file). A refused test, the "could not be listed" line and "Nothing is written" are tested
only; Revert, "Ask Again" and the filter past 20 models are compiled only.

Unlike the Swift app, and why: a field never shows the value that is kept, secret or not, and has no eye and no
"taken from the environment" note, because the tool reports no value of a provider's variable (`config show`
lists the tool's own settings); the catalog comes from `assistant providers`, which gives the number of a
provider's models, so the models are asked for one provider at a time, and only for a provider that is set up: the
real program (upstream `agent/src/providers.ts`, `catalog`) lists the models of every provider it knows, set up
or not, so asking for each would run it once a provider. The cost is one run for the list and one for each
provider that is set up and has models, at the opening of the page and after every save of Settings (a test
counts the runs of the stand-in: two and two); a way to get all at once belongs in the tool. A provider that is
not set up shows no models here (it can be neither tried nor used). A model chosen before the application
started is marked (the choice is read before the catalog; tested). 32 tests after the review.

Deviations and decisions of this slice:

- The application is outside the root workspace (`exclude = ["apps"]`), with its own lock and its own audit.
- The preferences are one file in the tool's folder, `~/.tool-agents/worktrail/app-preferences.json`.
- The assistant has no program yet: `start::NoAgent` answers every call with "not part of this build yet".
- `Workspace::page_pictures` was added to `worktrail-view` (the pages of a file of the node shown, as pictures).
- A native page is drawn by the engine over the window, so it is hidden while a question is asked and let go
  when its tab is left; an email the narrative asks for is shown in the page's place, not over it.

## Phase 8 — the assistant

By decision A1: carry `agent/` over and point it at `worktrail` (G1), or write `worktrail-agent` (G2). Either way
the assistant's screens of phase 7 talk to it through the protocol types of the contract, and upstream's agent tests
(the stand-in model) are the gate.

## Phase 9 — the Swift app on the core

`worktrail-ffi`, the XCFramework, the SwiftUI app moved into `apple/`, screen by screen from the command's JSON to
the view models (section 8, S2).

## Phase 10 — Linux and Windows

The ports of section 6 for the two systems, `rmail` as the mail command, packaging and install scripts (as
`../rmail-tool/scripts`), the Windows decision of section 9.

## What can stop or change the plan

| Risk | Where it is met | What then |
|---|---|---|
| The build needs a local disk and there are 14 GB free | Phase 0, and again in phase 7 | The build folder on a local disk; clean per crate; more disk for the virtual machine if the GPUI build outgrows it |
| PDF text differs between PDFKit and another reader, so version ids differ across platforms | Phases 4, 5, 10 | PDFKit stays on macOS; elsewhere workstreams are detected again; recorded as a known limit |
| The embedded web view cannot block the network on some platform | Before phase 7 | The pages are drawn natively on that platform, or opened without scripts |
| GPUI's API moves between versions | Phase 7 onwards | One pinned version; upgrades are their own task |
| Lists come out in another order (collation of Greek names), or a rewritten `node.json` loses or reorders keys | Phase 1 | `core::order::compare` on ICU collation; types that keep unknown keys; both with tests against upstream's output |
| The assistant in Rust (G2) has no library equal to pi-durable | Phase 8 | Stay on G1 |
