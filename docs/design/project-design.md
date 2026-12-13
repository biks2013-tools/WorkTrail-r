# WorkTrail-r — design

**Living document.** State: architecture of 2026-12-12 (Worktree request P-245); phases 0 and 1 of the plan are
built (five crates, all 162 commands; section 13). The decisions are in section 12; the order of work is in
[`../plans/plan-001-port-to-rust.md`](../plans/plan-001-port-to-rust.md).

## 1. What it is

WorkTrail-r is Worktree (`../worktree`) in Rust: the same tool that tracks projects and topics as a tree of plain
folders, with references, meeting links, copies of work emails and an assistant. It is built so that:

- the command line and the core components are separate from every user interface;
- one core serves a Rust user interface (GPUI, for Linux and Windows) and a Swift one (SwiftUI, for macOS).

Upstream is Worktree 0.4.0 as it stands on 2026-12-12 (commit `4c842c0` plus the uncommitted work of P-239). What it
does is described in Worktree's own documents, which this project points to instead of repeating:
`../worktree/docs/design/project-design.md`, `../worktree/docs/design/project-functions.md`,
`../worktree/docs/tools/worktree.md` and the Rules section of `../worktree/CLAUDE.md`.

Size of what is ported, measured:

| Part | Upstream | Lines |
|---|---|---|
| Command line and domain | `src/*.ts`, `src/lib/*.ts` (39 files, 162 commands) | 13,351 |
| Assistant | `agent/src` (62 tools, on the Node library pi-durable) | 3,884 |
| App: logic without a screen | `app/Sources/WorktreeKit` | 3,264 |
| App: screens | `app/Sources/worktree-app` (SwiftUI) | 11,552 |
| Tests | `test/cli.test.ts`, `agent/test`, `WorktreeKitTests` | about 5,000 |

Upstream's lines are long (the 13,351 lines of the command line are 625 KB), so the Rust side will be larger in lines.

## 2. What is wrong with today's shape, for this goal

Worktree already has one good seam: the app never touches the tree, it runs the command and decodes JSON. The rest
of its shape ties the core to one runtime and one screen:

| # | Today | Why it stands in the way |
|---|---|---|
| 1 | `src/main.ts` (134 KB) holds argument parsing, the help text, output and a good part of each command's logic | The logic cannot be called as a library; the only way in is a process |
| 2 | Every call of the app and of the assistant starts Node and the CLI | Tens of milliseconds a call; lists are read with several calls; no shared state, no change events |
| 3 | The JSON shapes are written twice: in TypeScript and by hand in `Models.swift` (913 lines) | A third user interface would write them a third time |
| 4 | macOS programs are called from inside domain modules (`osascript` + PDFKit in `pageText`, `pagePictures`, `workstreamPage`; `qlmanage` in `pictures`; `open`) | The core cannot run on Linux or Windows; nothing can be replaced for a test |
| 5 | PDF, old Word and RTF text for the assistant is read by the Swift app (the `extract` event) | A core function lives in one user interface |
| 6 | What the screen does without drawing (75 KB `AppModel.swift`, `AssistantModel.swift`, parts of the views) is in the SwiftUI target | It cannot be shared with a second user interface, and most of it has no tests |
| 7 | The assistant is a Node program on Node libraries | Node must be installed beside the app on every platform |

## 3. The architecture

### 3.1 Layers

Dependencies point downwards only. A layer never knows the one above it.

```
 User interfaces      worktrail-gpui (Linux, Windows; runs on macOS for development)
 (draw, nothing else) apple/ — the SwiftUI app (macOS)                [a WinUI front end, if ever: section 9]
                          │ Rust calls                │ worktrail-ffi (UniFFI)
 View logic           worktrail-view — what a screen needs without drawing: the Project Explorer's rows, a node's
                      tabs, selections, Show Hidden, the assistant's conversations and approvals, hot keys,
                      what the screen remembers, Markdown and email text prepared for drawing
 ─────────────────────────────────────────────────────────────────────────────────────────────────────────────
 Front doors          worktrail (the command line)      worktrail-agent (the assistant)      worktrail-ffi
                          └───────────────────────┬──────────────────────┘
 Operations           worktrail-core::ops — one typed operation per command (162 today): request → response,
                      with progress and cancellation. THE ONLY DOOR to the tree, the mailbox and the settings
 Domain               worktrail-core — tree, files, documents, emails, meetings, workstreams, story, prompts,
                      skills, trash, search … and every guard
 Formats              worktrail-office — ZIP, Word / Excel / PowerPoint read and write, diagrams, pictures
 Ports                traits in worktrail-core::ports; implementations in worktrail-platform
                      (mail command, PDF engine, office renderer, SVG, launcher, web client, clock, ids)
 Contract             worktrail-contract — every JSON shape as a serde type: command results, node.json,
                      email.json, the assistant's protocol, error kinds. Exported as a schema
```

### 3.2 Crates

One Cargo workspace (`resolver = "3"`, edition 2024), as `../rmail-tool`.

| Crate | Kind | Holds | May depend on |
|---|---|---|---|
| `worktrail-contract` | library | The JSON shapes and error kinds; `schema` feature writes JSON Schema (for Swift and TypeScript types); `uniffi` feature derives the records for the FFI | serde only |
| `worktrail-office` | library | `lib/zip`, `lib/ooxml-read`, `lib/ooxml-write`, `lib/office-diagram`, `lib/picture` | a deflate crate |
| `worktrail-core` | library | `config`, `errors`, the domain modules (one per upstream file), `ports`, `ops`, the two HTML pages | contract, office |
| `worktrail-platform` | library | The implementations of the ports, by operating system (section 6) | core, and the OS crates |
| `worktrail` | binary `worktrail` | Arguments → operation → JSON on stdout; `HELP`; `commands`; exit codes | core, platform |
| `worktrail-view` | library | View logic (section 5) | core, contract |
| `worktrail-ffi` | library (static, for Swift) | The operations and the view models through UniFFI | view, core, platform |
| `worktrail-gpui` | binary `WorkTrail` | The screens on GPUI | view, platform |
| `worktrail-agent` | binary or `agent/` (Node) | The assistant: decision A1 of section 12 | core, platform |

Rules that keep the separation real, checked by the compiler or by a test:

1. `worktrail-core` and everything under it has no user-interface crate, no async runtime and no terminal output.
   A test reads `cargo metadata` and fails if `gpui`, `tokio`, `wry` or `uniffi` appears under `worktrail-core`.
2. The domain modules are `pub(crate)`. Outside the crate only `ops`, `ports`, `config` and the contract types are
   visible, so a user interface or the assistant **cannot** read or write the tree any other way. This is upstream's
   rule "the app never reads or writes the tree itself", moved from a convention to the type system.
3. Every guard of upstream's Rules (nothing is deleted; `--confirm`; `mail send` only with the hash of what was
   shown; a mailbox folder the mailbox keeps for itself is refused; files that were in a folder before it became a
   node are not replaced; the address guard of `web read`; and the rest) is code in `worktrail-core` with a test in
   that crate. No guard is in a user interface, the command line's parsing or the assistant's instructions.
4. A user interface draws and forwards. Whatever can be decided without a pixel (what a row shows, whether a menu
   item is enabled, what a confirmation says) is in `worktrail-view` and has a test there.

### 3.3 Operations: the one door

Each command of upstream becomes one operation: a request type, a response type (both in the contract) and a
function in `ops`.

```rust
pub struct Context<'a> { pub config: &'a Config, pub ports: &'a Ports, pub progress: &'a dyn Progress, pub cancel: &'a Cancel }

pub fn doc_list(cx: &Context, request: DocList) -> Result<DocListResult>;
```

- **One table describes every operation**: its words (`doc version changes`), options, description, whether it
  changes anything. The command line builds its parser, `HELP` and the `commands` JSON from that table; the
  assistant builds its tool gate from it; a test checks that every operation is in it. Upstream keeps these in step
  by hand and by a test.
- **The command line is thin**: parse by the table, call the operation, print the response as JSON, map the error
  kind to the exit code (`usage` 2, everything else 1). No logic.
- **The GPUI app runs commands in process**, on a worker thread: no process is started. Corrected in phase 6
  (2026-12-12): it does not call the typed functions of `ops`. The command line is a library as well
  (`worktrail::Engine`: arguments in, the command's JSON value out, an input text and a progress listener given by
  the caller, never the process's own), and the view logic reads that JSON with its own typed models. The reason:
  the JSON of every command is what the side-by-side check proves; a typed door beside it would have had no such
  proof. The cost is one encoding and decoding in memory per command.
- **The Swift app** reaches the same operations through the FFI, or, at first, through the command's JSON
  (section 8).
- **The core is synchronous** (files and child processes, as upstream mostly is). Long operations report through
  `Progress` (upstream's `--progress` lines) and stop at `Cancel`. This keeps the core free of a runtime, which is
  what makes it easy to call from Swift, from GPUI's executor and from a test.
- **Changes are announced** (not built; as of phase 6 every change reads again and tells the other windows, as
  upstream). The intent: an operation that changed something returns, beside its response, which nodes changed
  and how (`Change`). The command line ignores it; `worktrail-view` uses it to read again only what changed, in
  every window (upstream: `Desk.changed`, `host.changed`, and reading everything again).
- **Writes are whole.** `node.json`, `email.json` and the marker are written to a temporary file and renamed; inside
  one process a lock per node keeps two operations from interleaving. Between processes the last writer wins, as
  upstream; a lock file is listed as a pending item, not built now.

### 3.4 What stays exactly as upstream

- **The data on disk**: the folders, `node.json`, `email.json`, `body.md`, `_documents`, `_emails`, `_meetings`,
  `_story`, `_work`, `.trash` and its index. A tree made by Worktree is read by WorkTrail-r and the other way round
  (the marker's name is decision A2).
- **The JSON of every command**, field for field, and the error kinds and exit codes.
- **The texts**: help, messages, the assistant's instructions, apart from the names of section 3.5.
- **The four-tier configuration with no fallbacks**: shell environment, the tool's `.env`, the local `.env`, flags.
- **What the program does not know, it keeps.** `node.json`, `email.json` and the marker are read into types that
  hold the keys they do not name, and written back with them, in upstream's key order and layout (two spaces, a
  final newline). Otherwise a tree touched by WorkTrail-r would lose what a newer Worktree wrote. A test rewrites
  files made by upstream and compares them byte for byte.
- **The order of lists.** Upstream sorts names with JavaScript's `localeCompare` (12 files, the tree's folders
  among them), which is the Unicode collation of the user's language, and writes dates in the two pages with
  `toLocaleDateString("en-GB")` in local time. The same order for Greek and mixed-case names needs the same
  collation in Rust (`icu_collator`, a dependency to vet), behind one function `core::order::compare`; a test
  compares both programs on a list of Greek, Latin, accented and numbered names.
- **The rules.** Upstream's Rules section is the list of requirements of the port. Where the user decided an
  exception (dates and request ids are in upstream's text), the exception is ported as it is and nothing wider.

### 3.5 Names

| Upstream | WorkTrail-r (proposed; decision A2) |
|---|---|
| `worktree` (command) | `worktrail` |
| `WORKTREE_*` | `WORKTRAIL_*` |
| `~/.tool-agents/worktree/` | `~/.tool-agents/worktrail/` |
| Worktree.app | WorkTrail |
| `worktree.json` (the root's marker), `node.json`, `node.released.json` | unchanged: they are the data format |
| `TAVILY_API_KEY` and the providers' variables | unchanged (vendor names) |
| — (upstream runs the assistant's program and the deck scripts with the Node it runs in) | `WORKTRAIL_APP_NODE`: the Node.js that runs them; required by those commands, no fallback (phase 5) |

The names live in one module (`worktrail_core::brand`), as rmail does, so messages are written with the constants.

## 4. The domain, module by module

One upstream file is one Rust module with the same functions in the same order, starting with
`//! Port of src/<file>.ts`, so that the two can be read side by side (the rule rmail follows). What moves is only
what the layers require:

| Upstream | Goes to | What changes |
|---|---|---|
| `main.ts` | `worktrail` (parsing, help, output) and `core::ops` (what each command does) | Split; the table of 3.3 replaces `HELP` + the option tables |
| `config.ts`, `errors.ts`, `settings.ts` | `core::config`, `core::errors`, `core::settings` | Running the assistant's program goes through a port |
| `store.ts`, `files.ts`, `documents.ts`, `annotations.ts`, `trash.ts`, `work.ts`, `bringIn.ts`, `archives.ts`, `search.ts`, `prompts.ts`, `skills.ts`, `mailFolders.ts`, `disclaimers.ts`, `attachmentReview.ts`, `lineage.ts`, `versionChanges.ts`, `workstreams.ts`, `story.ts`, `content.ts` | `core::<same name>` | Nothing but the language |
| `emails.ts`, `mailboxFolder.ts`, `outgoing.ts` | `core::<same name>` | The mail command is the `Mail` port (the stand-in of the tests becomes an implementation of it, and the real one still runs the configured program) |
| `meetings.ts` | `core::meetings` | Opening a meeting in untype goes through `Launcher` |
| `pageText.ts`, `pagePictures.ts`, covers in `workstreamPage.ts` | `core::<same name>` | PDFKit through `osascript` becomes the `Pdf` port |
| `pictures.ts` | `core::pictures` | `qlmanage` becomes the `Svg` port |
| `render.ts`, `decks.ts` | `core::<same name>` | LibreOffice and the deck scripts run through `Programs` |
| `web.ts` | `core::web` | The connection (with the address check on the address actually connected to) is the `Web` port |
| `workstreamPage.ts`, `storyPage.ts` | `core::pages` | The bridge of the page is written for both hosts (WebKit's message handler and the web view's IPC of GPUI) |
| `lib/*` | `worktrail-office` | — |
| the app's `DocumentExtractor` (PDF, old Word, RTF text) | `core::content` through `Pdf` and a text reader | Upstream's defect 5 of section 2 goes away: `file show` reads them |

## 5. View logic (`worktrail-view`)

Everything of the app that is not drawing. It is written once, tested without a window, used by the GPUI app
directly and by the Swift app through the FFI.

| Upstream (Swift) | In `worktrail-view` |
|---|---|
| `Models.swift` | `models` (`tree`, `mail`, `meetings`, `pages`, `documents`, `files`, `prompts`), `order` (names as `localizedStandardCompare`), `format`, `threads`. Corrected in phase 6: not gone, because the view reads the commands' JSON (section 3.3) |
| `WorktreeCLI.swift`, `AppConfig.swift` | Gone. `commands`: the trait `Commands` (a command's words in, its JSON out, with an input text and a listener for its steps), which the application implements over `worktrail::Engine`; settings through the `config` commands; `places` (a synced folder, the launch flags, which links may be opened) |
| `AppModel.swift` | `workspace::Workspace` (one per window), with `explorer` (the rows of the Project Explorer, the keys, the order), `pages` (what the two pages may ask), `sheets` (tabs, sheets, the trash dialog): the tree, the selection, the open node, its tabs' data, actions, what is in progress, errors to show |
| `Desk.swift` | `desk::Desk`: what is one for the app whatever the number of windows, and what one window tells the others |
| `AssistantModel.swift`, `Assistant.swift`, `Activity.swift`, `PromptHistory.swift` | `assistant` (`talks`: the conversations; `events`, `settings`, `health`, `extract`, `process`), `activity`, `prompt_history`. The agent's program is behind the traits `Agent` and `Transport` (phase 8): conversations, tasks, health, approvals waiting, the activity log, the input's history |
| `Markup.swift`, `EmailText.swift`, `TextContent.swift`, `DocumentView.swift` | `markup`, `email_text`, `text_content`, `document_view`: Markdown blocks, code colouring, quoting depth, conversations, long text cut for lazy drawing |
| `Shortcuts.swift` | `shortcuts`: every operation of the app with its title, group and default key, the user's changes, the clash check |
| `ViewMemory.swift`, `SplitMemory.swift` | `memory` (the trait `Store`; `MemoryStore`, `FileStore`), `split_memory`: what the screen remembers, kept in a preferences file of the app (never in the tree) |
| `Clipboard.swift` | `paste`: what a pasted item becomes (the clipboard itself is the user interface's) |
| Decisions inside the views (what a row shows, which buttons a tab has, what a confirmation says) | View models per tab, returning plain values a screen draws |

A view model is a plain Rust object: methods to act, a snapshot to draw, and a callback when the snapshot changed.
GPUI wraps it in an entity and calls `notify`; Swift wraps it in an `@Observable` class. As built (phase 6): its
methods block and are `Send + Sync`; the application runs them on the window's `worker::Worker` (one thread, in
order), so the caller is never blocked, and a test calls them directly. There is no async runtime and no timer in
it: the application calls `send_view`, `tick` and `refresh_soon` when its own timers fire.

## 6. Ports and platforms

| Port | What the core asks | macOS | Linux | Windows |
|---|---|---|---|---|
| `Mail` | The about 20 calls of the mail command, as JSON | `m365mail` (program) | `rmail` (`../rmail-tool`, the Rust reproduction of the same command) [assumed: that it has every call Worktree makes was not checked] | `rmail` [assumed] |
| `Pdf` | Page count, page text, page pictures, covers | PDFKit, called directly (no `osascript`); today through `osascript` with upstream's scripts (section 13) | a PDF library (section 7) | the same library |
| `Renderer` | Word / PowerPoint → PDF | LibreOffice (`WORKTRAIL_SOFFICE_COMMAND`) | the same | the same |
| `Svg` | SVG → PNG | a Rust renderer everywhere (no `qlmanage`); today Quick Look on macOS and nothing elsewhere (section 13) | same | same |
| `Launcher` | Open a file, show it in the file manager, open a terminal with Claude Code, open a meeting | `open`, cmux / Ghostty / herdr, untype | `xdg-open`; terminals to be configured | `start`; terminals to be configured |
| `Web` | One GET to addresses the core checked, one POST, a name's addresses. The guard is in the core (`web.rs`): every address a name stands for is checked before any connection, each redirect is followed by the core and checked again (at most 5), and the port connects to nothing but the checked addresses | `SystemWeb` (`ureq`, its resolver replaced; no proxy, no cookies, no redirect of its own, no header of its own) | same | same |
| `Programs` | Run a named program with built arguments and a time limit, or start one and leave it (the assistant's program, the six deck scripts, a terminal for `node claude`, untype-studio); whether a file can be run. Built in phase 5 (`SystemPrograms`). It also does today what `Launcher` is for; LibreOffice and the mail command still have their own ports | one implementation | same | same |
| `Clock`, `Ids` | Now; a new random id | system | same | same |

Tests give the core fakes for every port: no mailbox, no network, no LibreOffice, fixed time and ids. That is
upstream's "the suite needs no network and no mailbox", with the stand-in mail script kept for the tests that run
the built command.

Known difficulty, carried over from `../worktree-node-tools` (measured there): the ids of a document's versions are
hashes of the text of its pages. Two PDF readers give different text, so a tree whose workstreams were detected on
macOS (PDFKit) gets other ids on Linux. The port keeps PDFKit on macOS so that existing trees stay as they are, and
records the reader with what it caches; moving a tree between platforms means detecting its workstreams again. It is
a pending item, not solved by this design.

Not available outside macOS, whatever the design: untype (the meetings are still read where their folders exist),
M365Mail the app ("open the draft" opens rmail's app instead), the nbg-design deck scripts as far as they need
macOS.

## 7. The stack

Verified on this machine on 2026-12-12 (a macOS virtual machine, 4 cores, the project on a VirtioFS shared volume;
Rust 1.100.1):

| Checked | Result |
|---|---|
| `cargo build` with the build folder on the shared volume | **Fails** for real crates (`failed to map object file … memory map must have a non-zero length`). The build folder must be on a local disk: `CARGO_TARGET_DIR`, or `build.target-dir` in a `.cargo/config.toml` that is not committed |
| Local disk | 14 GB free. A GPUI hello window alone takes 1.8 GB of build folder (579 crates) |
| GPUI from crates.io (`gpui` 0.3.0 + `gpui_platform` 0.3.0, Apache-2.0) | Builds in 40 s on 4 cores once fetched. With default features it needs Xcode's Metal Toolchain, which is not installed here (`xcodebuild -downloadComponent MetalToolchain`); with `runtime_shaders` it builds without it |
| The window | Opens and draws. Text was not checked (the spike loaded no font) |
| GPUI 0.3.0's examples | Include `native_view.rs`: a live `WKWebView` composited in a GPUI window, with keys and focus shared |

Verified again on 2026-12-12 for phase 7 (macOS 27.2.1, arm64; the checks of plan 001, phase 7):

| Checked | Result |
|---|---|
| `gpui-kit` 0.13.0 (default feature `gpui-pre`: GPUI republished as `gpui-pre` 0.3.16; `gpui-base` and `gpui-component` 0.13.0) | Builds in about a minute without the Metal Toolchain (it enables `runtime_shaders`). Greek text is drawn and typed. Its `test-support` feature gives windows without a screen for tests |
| `gpui-webview` 0.13.0 (wry 0.57.4, WKWebView on macOS) | A page in a GPUI window with nothing reaching the network, given the five guards of 7.2, and a bridge both ways |
| A PDF as page pictures in a scrolled list | The page in view is known from the scroll position |
| The application's lock (`apps/gpui/Cargo.lock`) | 956 crates. `cargo audit`: no vulnerability; 9 warnings (8 crates unmaintained, 1 unsound), all in what GPUI and wry bring. See `Issues - Pending Items.md` |
| Linux | **Nothing of the above was run on Linux** |

The rest of the stack, with sources and versions, is in
[`../reference/research-gpui-rust-stack.md`](../reference/research-gpui-rust-stack.md); the choices it leads to are
in section 7.1.

### 7.1 Choices

Versions as read on 2026-12-12; each is vetted again on the day it enters a manifest.

| For | Choice | Why, and what is not proven |
|---|---|---|
| User interface | **As built in phase 7: `gpui-kit` 0.13.0 pinned exactly, which brings GPUI as `gpui-pre` 0.3.16.** Read before it: `gpui` 0.3.0 with `gpui_platform` 0.3.0, pinned exactly (Apache-2.0; its own repository `zed-industries/gpui` since this release) | Pre-1.0: a release can break the API. Windows is shipped (Direct3D 11), Linux on X11 and Wayland |
| Components | `gpui-kit` 0.13.0 (Longbridge, Apache-2.0; the former `gpui-component`), which pins `gpui` 0.3.0 [not verified: crates.io shows its default feature as `gpui-pre`, a republication of GPUI; one build with a Greek label settles the pin, the text and whether `runtime_shaders` passes through] | Tree, virtualised lists and tables, tabs, split panes, text area, menus, dialogs and sheets, Markdown, a diff view, a settings screen. rmail uses 0.10 and its cookbook applies with the changes of three versions |
| Pages (workstreams, Project Narrative, HTML files) on Linux and Windows | `gpui-webview` 0.13 (wry) | **Weak spot.** Calls itself experimental. On Linux it needs X11 or XWayland for the whole app and brings GTK3 bindings RustSec marks unmaintained. On Windows the page covers GPUI menus and popovers. It has the bridge (`window.ipc.postMessage`). **Nothing in it blocks a page's network**: a custom protocol with a content policy that allows nothing is the candidate, unproven. Checked before phase 7; if it fails, the two pages are drawn natively from the same data and HTML files are shown without scripts |
| Pages on macOS, while the GPUI app is used there | **As built in phase 7: `gpui-webview` here too, with the five guards of 7.2** (one page view for every system; only the two guards of the engine are per system). Read before it: GPUI's `NativeView` with a `WKWebView` and the same content rule list as upstream's `HTMLView` | The network block that exists today, kept |
| PDF | **In the application (phase 7): no PDF library; the pages are pictures from `file pictures`, behind the core's port.** In the core: macOS: PDFKit, called directly. Elsewhere: `pdfium-render` 0.9.7 (a PDFium library shipped beside the app) or `hayro` 0.10 (pure Rust; its text extraction is marked experimental) | Chosen in phase 4 by measuring which gives text closest to PDFKit's on sample files. `mupdf` is AGPL: not used |
| Rust to Swift | UniFFI (MPL-2.0) 0.32.x, the version the C# bindings follow (`uniffi-bindgen-cs`), so that section 9's W2 stays possible; 0.33.0 is the newest | Used by Mozilla, the Matrix SDK and Bitwarden. Swift `async` and callbacks implemented in Swift are supported |
| JSON | `serde`, `serde_json` at least 1.0.157 (three advisories in 2026 below it) | — |
| ZIP and Office files | Upstream's own ZIP reader and writer, ported, over a deflate crate | No `zip` crate: fewer dependencies. The parts are the same once unpacked; the packed bytes depend on the deflate library |
| Arguments | Upstream's own table-driven parser, ported | No `clap`: the table of 3.3 is the parser |
| Hashes, ids | `sha2`; the system's random source | — |
| Dates | `jiff` | `chrono` is marked unmaintained (RUSTSEC-2026-0543) |
| SVG to PNG | `resvg` 0.51 | Replaces `qlmanage` on every system |
| HTTP (`web search`, `web read`) | In `worktrail-platform`, behind the `Web` port: `ureq` 3.6.0 with `rustls` (chosen in phase 5: small, blocking as the core is; `reqwest` would bring an async runtime). Its resolver is replaced so that a connection goes only to the addresses the core checked; that hook is outside its stability promise, so an upgrade needs a look. Trust roots are Mozilla's (`webpki-roots`), not the system's: open (Issues, item 46) | The core does not see which; `url` and `encoding_rs` in the core for addresses and encodings |
| The assistant in Rust, if G2 | `rig-core` 0.47 or `genai` 0.7 for the providers; the durable store and the Azure adapters written here | There is no official Rust port of pi; the crates named `pi-ai` on crates.io are a third party's. Neither library covers Anthropic on Azure |

### 7.2 The page view's guards

A page of the tool (the workstreams, the Project Narrative) shows text of emails and attachments, and the narrative
is a model's text; its scripts run. Upstream's `HTMLView` relies on WebKit's content rule list. Checked for this
project (plan 001, phase 7), that list alone is not enough, and neither is a content security policy alone. The
page view (`apps/gpui/src/page.rs`) has five guards and shows nothing when one cannot be put in place:

1. The page is served by the application under `worktrail://localhost/`: only files inside the page's own folder
   (the path is resolved, links out of the folder are not followed), each with a content security policy that
   names no address of the network (`default-src 'none'`, `connect-src 'none'`, `webrtc 'block'` …) and `nosniff`.
2. A move to any address but its own is refused. 3. A new window is refused.
4. The engine's rule list blocks every request that is not `worktrail:`; the page is loaded only after the list is
   installed. This is what stops a bare connection opened by `<link rel=preconnect>`.
5. The engine's peer connections (WebRTC) are switched off. With guards 1 to 4 a page still sent STUN packets over
   UDP, also from a `srcdoc` frame.

Guards 4 and 5 are WebKit's (the second through a private switch, asked for by name and required). On Linux and
Windows the equivalents (WebKitGTK's and WebView2's settings) are not written and not checked: there the page view
answers that it does not show the page. The web view keeps nothing (`incognito`).

The bridge: the pages' script is upstream's and speaks to `window.webkit.messageHandlers.worktree`. Served here,
that name is replaced by `window.worktrailBridge`, an object the application defines before the page's own scripts
and that exists on every system; answers go back through the page's `worktreeReply`. What a page says is read
into one of a fixed list of requests and checked against what the page was written with (`worktrail-view`'s
`pages`), as before. This settles the question pending item 51 left open.

## 8. The seam to Swift

The long-term plan is one core for a Rust and a Swift user interface. Three ways to cross from Swift to Rust:

| Way | What it is | For | Against |
|---|---|---|---|
| S1. The command's JSON | A copy of the Swift app in `apple/` runs `worktrail` and decodes its JSON, as today | Works the day the command reaches parity; proves parity on real use | A process per call; types still mirrored (but generated from the contract's schema instead of by hand); no shared view logic |
| S2. UniFFI | The core and the view logic as a static library in an XCFramework; Swift types, async functions and callbacks are generated | In process; typed; view logic shared; the same definitions can give C# or Kotlin later | A build step for the framework; every type that crosses must be a record, enum or object UniFFI knows |
| S3. A C function `call(json) → json` | The contract over a C ABI, written by hand | Smallest surface | Hand-written memory rules; no typed view models; nothing S2 does not do better |

**Proposed: S1 first, then S2.** S1 costs almost nothing and lets the existing Swift app run on the Rust core early,
which is the strongest parity test there is. S2 follows screen by screen: a SwiftUI view stops calling the command
and reads a view model of `worktrail-view`. Because S1 and S2 both stand on the same operations and the same
contract types, a screen can move without the others.

S1 is not "point the existing app at the new command": upstream's app starts Node with the CLI's path as its first
argument (`WorktreeCLI.swift`), and writes `WORKTREE_*` settings; and upstream is not changed from here. So the app
is copied into `apple/` when S1 starts, with two changes: it runs a program instead of Node plus a script, and it
uses the names of section 3.5. The same holds for the assistant under G1 (`agent/src/cli.ts` runs Node) and for the
copy of upstream's tests (section 11): each is a copy with a written list of substitutions, as rmail's
`parity-substitutions.sed`, never an edit of upstream.

## 9. Windows

The question was whether Windows has a better proposal than the Rust user interface.

### 9.1 Options

| Option | What it is | For | Against |
|---|---|---|---|
| W1. GPUI | The same `worktrail-gpui` as Linux | One user interface for two systems; GPUI's Windows backend is shipped (Zed runs on it); no extra language | Not native controls; accessibility is young; the embedded page covers menus and popovers on Windows |
| W2. WinUI 3 in C# over the core | A third front end, drawing `worktrail-view` through UniFFI's C# bindings | Native controls, WebView2 and accessibility as Windows gives them; the natural counterpart of SwiftUI on macOS | A third user interface to write and keep in step; the C# bindings are a community project one UniFFI version behind |
| W3. WinUI 3 from Rust | — | — | Not possible: Microsoft archived `windows-app-rs` |
| W4. Tauri (the screens as a web page in WebView2) | A web front end over the Rust core | The two HTML pages and Markdown are at home; one web UI could also serve a browser version (Worktree's plan 007) | A third user interface in a third language, and the guards of plan 007 for untrusted pages apply to the whole app |

**Recommended: W1 now, W2 kept possible.** The better proposal for Windows, if native feel matters there, is W2;
but its cost is a whole front end, and what makes it cheap later is already in this design: the view logic is
shared (section 5), so a WinUI front end would only draw. Nothing has to be decided for Windows until phase 10; the
one thing to do now is to pin UniFFI at the version the C# bindings follow. This is a judgment from what the
projects publish, not a measured comparison.

## 10. The assistant

Upstream's assistant is 3,884 lines on four Node packages (`@earendil-works/pi-durable`, `pi-ai`, `chord`,
`pi-schema`): the conversation loop, durable conversations in SQLite, streaming, the model catalog and providers.
Its own code is the 62 tools, the instructions, the approvals (`host.approve`, `"each"`, `"web"`), the hold on nodes
between tasks, and the JSON-lines protocol to the app.

| Way | What it is | For | Against |
|---|---|---|---|
| G1. Keep the Node program | `agent/` carried over as it is (names changed), run as a helper; its tools run `worktrail` | What `../rmail-tool` does. Works at once; the libraries keep being upgraded with untype's and rmail's | Node must be installed on every platform; not Rust |
| G2. Rewrite in Rust | `worktrail-agent`: the loop, the store of conversations, the providers, the tools calling operations in process | One language, one binary, no Node; tools become function calls | The harness and the providers are the libraries' work, not upstream's: a rewrite of something that was never written here. Existing conversations (`state.sqlite`) would not carry over. The largest single piece of the port |
| G3. G1 now, G2 as the last phase | The seam is the protocol, which is in the contract either way | The app is usable early; the decision to rewrite is taken with the rest working | Node stays until then |

**Proposed: G3.** In all three the guards stay where they are today, in code: the tool table (`WRITES` / `READS`,
which a tool must be in or the assistant does not start), `host.approve`, the refusals when unattended, and no tool
that deletes, sends otherwise, reads or writes prompts or settings. The protocol types are in the contract, so the
view logic does not know which of the two programs it talks to.

## 11. How parity is proven

1. **Upstream's own tests against the Rust command.** `test/cli.test.ts` runs the built CLI against temporary
   folders and a stand-in mail command. A copy of it in `parity/`, with the command to run given by a variable, is
   run against `worktrail`. It needs Node for the tests only.
2. **Side by side.** A script (`test_scripts/`) runs the same sequence of commands with both programs on two copies
   of a scratch tree and compares the JSON, with ids and times normalised.
3. **The table of commands**: `worktrail commands` must list what upstream's `worktree commands` lists.
4. **Rust tests** in each crate for every guard and for what the layers added (operations table, ports, view logic).
5. **The baseline** is written down (`upstream/worktree.json`: commit, date, the hash of every ported file), as
   `../worktree-node-tools` does, so that a later change upstream shows as a file whose hash moved.
6. The Rust command is never run against the real data folder or the real mailbox while it is being built:
   temporary folders and stand-ins only. The first run on real data is the user's decision.

## 12. Decisions that are the user's

Decided by the user on 2026-12-12 (Worktree P-245): **A1 = G3** (the Node assistant now, Rust as the last phase),
**A2 = own names, the same data** (the table of 3.5), **A4 = S1 then S2**. A3, A5 and A6 go ahead on the proposals
until the user says otherwise.

| # | Decision | Proposed |
|---|---|---|
| A1 | The assistant: G1, G2 or G3 (section 10) | G3 |
| A2 | Names and living beside Worktree (section 3.5): own command, variables and settings folder, the same data format and marker, so both read one tree. What is then **not** shared, because it lives in the settings folder: the settings and keys, the application's prompts, the skills, the assistant's conversations, the caches | As the table of 3.5 |
| A3 | Windows (section 9.1) | W1 (GPUI), with W2 kept possible |
| A4 | The seam to Swift (section 8) | S1 then S2 |
| A5 | Dependencies: Worktree's command has none; Rust cannot reasonably have none. A small vetted set, each recorded in `Issues - Pending Items.md` | Section 7.1 |
| A6 | Installing Xcode's Metal Toolchain on this machine, or building with `runtime_shaders` | `runtime_shaders` for development here; the toolchain where releases are built |

## 13. What is built

As of 2026-12-12 (phases 0 to 6 of plan 001; the view logic of phase 6 is told at the end, under "View logic (phase 6)"; the table below is as it stood after phase 4, and what phase 5 added is told after it, under "Workstreams, the story and the rest (phase 5)"):

| Crate | Modules | Ports of |
|---|---|---|
| `worktrail-contract` | `lib.rs`: the answers of the 63 commands of phases 0 to 2, the error body, `Object` (the mail commands answer JSON objects built in the core: see below) | the shapes in `src/store.ts` and `src/main.ts` |
| `worktrail-core` | `brand`, `errors`, `config`, `ports` (`Clock`, `Ids`), `json`, `paths`, `text` (NFC, JavaScript's white space, the order of names, `safe_name`), `store`; the reading parts of `files`, `emails`, `meetings`, `trash`, `files`, `annotations`, `work`, `bring_in`, `documents`, `archives`, `content`; the reading part of `emails` with `attachmentRestored` and `removeAttachments`, and of `meetings`; `ops::tree`, `ops::trash`, `ops::files`, `ops::documents` | `errors.ts`, `config.ts`, `store.ts`, parts of `files.ts`, `emails.ts`, `meetings.ts`, `documents.ts`, `trash.ts`, `annotations.ts`, `work.ts`, `bringIn.ts`, `archives.ts`, `content.ts`, 62 handlers of `main.ts` |
| `worktrail-office` | `zip` (read, write; deflate by `miniz_oxide`), `ooxml_read` (the text of Word, Excel, PowerPoint files; upstream's patterns, by `regex`), `ooxml_write` (Word from Markdown, Excel and PowerPoint from JSON), `office_diagram` (boxes and arrows as Office shapes), `picture` (sizes of PNG, JPEG, SVG; the middle of a PNG), `js` (numbers written and rounded as JavaScript does, its white space, lengths in UTF-16) | `lib/zip.ts`, `lib/ooxml-read.ts`, `lib/ooxml-write.ts`, `lib/office-diagram.ts`, `lib/picture.ts` |
| `worktrail-platform` | `mail` (`ProcessMail`: the mail command run as a program; `libc` for the signals), `machine` (`Machine`: Quick Look, LibreOffice, and PDFKit through `osascript`, each run with a time limit) | `mail`, `mailRaw` of `emails.ts`; `mailWith` of `outgoing.ts`; the programs run by `pictures.ts`, `render.ts`, `pagePictures.ts`, `pageText.ts` |
| `worktrail` | `main.rs` (the frame), `args.rs` (Node's `parseArgs`, strict), `commands.rs` (arguments to operations), `help.txt`, `commands.json` | the frame of `main.ts` |

How the design's rules are held today: the domain modules are `pub(crate)`; `tests/layers.rs` fails if anything
under the core is a user interface or a runtime; `tests/tree_rules.rs` checks, through the operations, that removing
needs a yes and erases nothing, that releasing keeps the folder and adopting brings the same node back, that a
project collection outside the root is never moved or trashed, that `refresh` only writes `node.json` files, that
unknown keys of `node.json` keep their place, and that ids and times come from the ports.

Mail (phase 3). The core's mail modules are `emails`, `disclaimers`, `mail_folders`, `mailbox_folder`,
`attachment_review` and `outgoing` (one per upstream file), with `hash` (SHA-256, written by hand with test
vectors: no cryptography crate) and the operations in `ops/mail.rs`. What reaches the mailbox goes through the port
`Mail` (`run` a call of the mail command, `pause` between tries); `Context` carries it, and `Context::system` gives
`NoMail`, which fails every call, so a caller that wants mail must give an implementation. `ProcessMail` of
`worktrail-platform` is the one for a real machine; the tests of the core give a recording stand-in
(`tests/mail_rules.rs`), and the side-by-side check gives both programs upstream's stand-in mail command
(`test_scripts/fake-mail.cjs`). While `drafts send` waits out the undo-send delay, `ProcessMail` passes TERM, INT
and HUP on to the mail command instead of ending, as upstream's `mailWith` does, so stopping the program cancels
the send (`crates/worktrail/tests/send_cancel.rs`).

A deviation from section 3.2, stated: the answers of the mail commands are `serde_json` objects, not types of
`worktrail-contract`. An email is the object its `email.json` holds, with keys this program does not know, and its
views are that object with a few keys more, as upstream's spreads; typing them now would have meant deciding the
contract's shape before the Swift seam needs it. They are to be typed when `worktrail-ffi` is built (phase 8);
until then the side-by-side check is what holds their shape.

Making and reading documents (phase 4). The core's modules are `pictures`, `render`, `page_pictures`, `page_text`,
`version_changes` (one per upstream file) and `lineage` (of upstream's file only what comparing two versions needs:
`words`, `changes`, and `pageTitle` of `workstreams.ts`); `make_document` and `new_document` are in `documents`.
Three ports more (`Svg`, `Renderer`, `Pdf`, in `ports.rs`): `Context::system` gives `NoMachine`, which draws and
reads nothing, and `Context::with_machine` takes the real ones. What a port is asked is decided in the core (which
pages, where the pictures go, what is kept); an implementation only runs the program. The moment written into a
made file comes from `Clock`.

The writers must give upstream's files part for part, and a hand port of 1,400 lines of string building does not do
that by being read: `test_scripts/make-ooxml-vectors.mjs` runs upstream's built `spans`, `markdownBlocks`,
`makeOffice`, `emptyOffice` and picture functions on a set of awkward inputs and keeps what they gave
(`crates/worktrail-office/tests/vectors/ooxml.json`); `tests/ooxml_vectors.rs` compares under plain `cargo test`.
Upstream's inline pattern looks behind and ahead, which `regex` does not, so `spans` is a scanner written by hand
(`inline_at`); the vectors are what holds it to the pattern.

Three deviations, stated. (1) Section 6 has PDFKit called directly and a Rust SVG renderer; `Machine` runs what
upstream runs (`osascript` with upstream's two scripts, unchanged, and `qlmanage`), so that the pictures and the text
of a page are upstream's on macOS and no dependency is added. On Linux and Windows `Svg` says it is not there and
`Pdf` fails with upstream's message; the direct implementations come with phases 7 and 9. (2) A version of a file in
the tool's folder is named by 20 hex digits of a SHA-256 of its path, size and time in nanoseconds; upstream's are
of a SHA-1 with the time in milliseconds. The two programs keep their caches apart, so nothing reads the other's
names. (3) The answers of these commands are `serde_json` objects, as the mail commands' are.

A node is held by its place in `Tree::all` (`NodeIx`) where upstream holds references with `parent` and
`children`; `node.json` is `NodeData`, an object with its keys in order.

Files are read with their keys in the order JavaScript gives them (`json::js_order`: keys that are whole numbers
first, by number), because upstream reads every file with `JSON.parse` and writes it back so: a folder named
"2024" that is marked or annotated would otherwise change place in `node.json` between the two programs.

A ZIP file keeps its times on the wall clock of whoever wrote it; the formats crate gives and takes them as such
(`DosTime`), and the core turns them into moments with the zone of the `Clock` port.

Workstreams, the story and the rest (phase 5). All 162 commands are in `commands.rs`. New modules of the core,
one per upstream file: `settings` (`config …`, `assistant …`, `node claude`), `prompts`, `skills`, `meetings`
(whole), `search` (with `check`), `decks`, `web` (with `web_port`: the `Web` trait and its types), `lineage` (the
versions), `workstreams`, `workstream_page`, `story`, `story_page`, `dates`, `hash` (`sha1_hex`, for the ids of
versions). New in `ops`: `settings`, `meetings`, `decks`, `web`, `workstreams` (which holds the story's commands
too). New ports: `Programs` and `Web` (section 6); `Pdf` got `covers` (JPEG pictures of pages, for the covers of
the page of workstreams and for `workstream pictures`). `Context` carries `programs`, `web` and `program` (the
path of the running binary, which the assistant's program is given as the command line to run). New in
`worktrail-platform`: `programs.rs` (`SystemPrograms`), `web.rs` (`SystemWeb`), `covers.jxa`.

The two HTML pages are upstream's style and script with data written by the core. Their fixed parts
(`crates/worktrail-core/src/pages/`) are cut out of the pages upstream itself writes, by
`test_scripts/extract-page-templates.mjs`, and included as they are; only what changes (the data of the
workstreams as JSON, the chapters of the story as escaped HTML) is written by Rust (`workstream_page.rs`,
`story_page.rs`). They speak to the app as `messageHandlers.worktree`.

Deviations of phase 5 (the whole list is item 48 of the issues): (1) `WORKTRAIL_APP_NODE` (section 3.5).
(2) The web's address guard stands before the connection (resolve, check every address, connect only to those)
where upstream's stands inside the connection's lookup; the effect is the same and there is no second lookup.
(3) At the application's level `prompt update` and `prompt remove` do what they say here; upstream's change
nothing there (Worktree BUG-047). (4) An `email.json` without `to` is read as an email to nobody; upstream stops
(Worktree BUG-046). (5) `config show` lists one setting more (`WORKTRAIL_APP_NODE`).

How phase 5 is proven: upstream's own test file run against `worktrail` (`test_scripts/upstream-tests.mjs`, 71
of 73, 2 left out by name with their reasons); vectors from upstream's built code for the lineage (ids, links,
page changes), the address of an email in Outlook on the web, a chapter's text as the page writes it, and the
web's pure parts; rule tests with fakes for decks and the web; and the side-by-side check, which compares the
written pages to the letter. Not compared side by side, held by upstream's test file only: `assistant …`,
`deck …`, `config show / check`, `meeting move`, the cmux and herdr ways of `node claude`.

### View logic (phase 6)

`crates/worktrail-view` (about 11,900 lines; 173 tests in `tests/`), section 5 as built. It depends on
`worktrail-core` (for `Error`) and `worktrail-contract` only; `tests/layers.rs` of the core checks that, and that
none of its sources reads the environment or the clock or starts a program. What it needs is given to it:

| Trait | What the application gives | In the tests |
|---|---|---|
| `commands::Commands` | a command's words → its JSON (`worktrail::Engine` in process) | `Bench`: a hand-built `Engine` on a temporary tree, upstream's stand-in mailbox |
| `memory::Store` | the application's preferences (`FileStore`: one JSON file, written whole) | `MemoryStore` |
| `assistant::talks::Agent`, `assistant::Transport` | the assistant's program: its choice of model, starting it, its lines (phase 8) | `FakeAgent`, `Wire` |
| `assistant::talks::Clock` | the time and ids of questions | `Hand` |
| `workspace::Watcher`, `assistant::talks::Heard` | "the snapshot changed" | counters |

`crates/worktrail` is a library and a program: `Engine::call(argv, &Given)` runs one command through the same
table as the command line, with the settings, home and working folder the engine was built with; `Given` carries
the input for "-" (`Input::Nothing` is an error for a command that asks for it, never a read of the process's
input) and the listener of `--progress` steps. `main.rs` is the same call with the process's own.

The guards that live here, each with a test: a page's request is answered only for what the command listed for
that page (`pages`; a file from elsewhere asks nothing of the tool); attachments are marked or sent to History
only when the node's list holds them; a confirmation has one button for Return (the approving one) and one for
Escape, a send never offers "Allow All" and such an answer is not passed on, the web's wider answer is worded
for the conversation (`talks`); one assistant for the application, shown in one window (`desk`); a synced folder
waits for the user's yes (`workspace`, `places`); a link is given to the application to open only when it is http(s) or
mailto (`Workspace::open_link`, `places`; new against upstream; it holds only if the application opens links
through it, since `email_text` returns links of any scheme).

Ported as upstream has them, though odd (each noted in `Issues - Pending Items.md`): the Safe Links unwrapping
accepts any target; times of conversations are compared as text; a `refused` event is not shown.

### The GPUI application (phase 7, begun 2026-12-12)

`apps/gpui`: crate `worktrail-gpui` (library and the program `worktrail-app`), a Cargo workspace of its own. It
draws and nothing else: what it shows is the snapshot (`View`) of a window's `Workspace`, what it does is a call
of that `Workspace` on the window's own worker thread, and the tree is reached only through `EngineCommands`
(`engine.rs`: `worktrail-view`'s `Commands` over `worktrail::Engine`, in process, with the progress passed on).

| File | What |
|---|---|
| `engine.rs` | The door to the tree |
| `start.rs` | The engine, the preferences (`FileStore` on `~/.tool-agents/worktrail/app-preferences.json`), the `Desk`; `NoAgent` until phase 8 |
| `shell.rs` | A main window (`Shell`): Explorer, header, tabs, lists, the viewer, the question in front, the start screens; `bind_keys`, `open_main` |
| `shell.rs` (rows) | A row's menu is a `RowDo` naming the row by what it is; the node's side has its own keys; an email's card (`email_card`) stands above its text |
| `forms.rs` | The sheets: one form in front of the window for the model's `ActiveSheet`, or for a name the window asks for by itself (`Local`: a file's or a document's name, a new folder, a new document) (new node, rename, move, add a reference, a note, what an update found); Return does it, Escape closes it Also "Send documents by email" (`mailing`: the ticked documents; `doc mail`, a draft, never a sending) and the review of older attachments (`review`: the ticked proposals and whether the others are settled; `settle_review`), opened by "Send by Email…" in Documents and "Review Old Versions (n)…" in Attachments (`shell.rs`, whose `open` and `when` the forms use). And the node's mailbox folder (`Local::MailboxFolder`, `mailbox`: the folders read in the background, the chosen one, what the tool refused), opened from the header's "Mailbox Folder…". |
| `keys.rs` | The hot keys: each `ShortcutAction` bound to an `Operate` action in the main window, the menu bar, the user's changes kept in the preferences |
| `settings.rs` | The Settings window; of its pages, General (from `config show`, saved through `config set` / `unset`; `config check` on its button only) and Hot Keys A row's state is an icon (not set, set, found by the check, a problem); "Choose…" (the open panel) only for the settings the Swift app chooses that way (`path_kind`: the two folders, the programs, the Ghostty application; the others are typed, BUG-071); where Claude Code opens is picked from four buttons and saved when chosen; a secret field has an eye, the hot keys' search a clear button. |
| `prompts.rs` | The editor of the user's prompts at one level (the application's on the Prompts page of Settings; a node's when its settings sheet exists) |
| `adopt.rs` | The sheet "Which folders are in the tree": draws `worktrail_view::folders::ScanModel`, reads the folders (`scan`) in the background |
| `models.rs` | Settings ▸ Models: the assistant's providers, their fields, a model's test and the choice of the assistant's model |
| `tools.rs` | Settings ▸ Tools: the assistant's tools by group and their switches, kept in the page until "Save" |
| `page.rs` | The page view and its guards (7.2); with no script for an HTML file whose scripts the user turned off; an address the page goes to outside its folder is handed to the window, never followed |
| `pagebar.rs` | The two pages' top line (what each holds, Ask the Assistant…, Export…, Update), the address each opens at (after `#`: the version in focus, the hidden ones, the taller lanes; the list of chapters, the language), the requests of the page of workstreams (checked by `pages::workstream_request`), the narrative's email with its conversation |
| `lists.rs` | The rows of the lists of Files, Documents, Emails, Attachments and Meetings: several chosen (⌘, ⇧), the keys of a list (bound in the window, taken only while the node's side has the keys), dragging, what is remembered of each list A row carries its marks as icons with what they mean (`badges`: a note, an invitation, hidden, attachments with their count, a document, filed apart) and may carry one link at its end (`link`: an attachment's email, its subject as the hint); its facts give way before its name. A row to choose once it is listed (`choose_soon`): a document just made or renamed (BUG-068). |
| `tabs.rs` | Files and Documents: the bars, the rows' menus, the viewer's header, versions and the Changes panel |
| `mailtab.rs` | Emails (folders of the user's, conversations), Attachments (columns, folders, History) and Meetings A conversation is read whole (`conversation_pane`): a card per message that opens and closes, the chosen message with its card's buttons and scrolled to; its "Clean Disclaimers…" takes the conversation read, whichever of it is chosen (BUG-070). A meeting's menu names its two sides "My Side (microphone)" and "The Others (system)" (BUG-069). Return on an attachment opens it. |
| `clean.rs` | The sheet that cuts disclaimers out of saved emails, by disclaimer or by email |
| `addemail.rs` | The Add Emails window of a main window: the mailbox searched, a message read, the chosen saved (here or in another node) |
| `owned.rs` | What the windows know of one another: the main windows by id, the windows that belong to one (closed with it), where each was left |
| `icons.rs` | The icons (Lucide, as the kit bundles them; a few more added by `icon_assets!`) and the program's assets |
| `markdown.rs` | Markdown from files, notes and emails drawn by the kit's view, made safe for untrusted text (no picture fetched, no raw HTML, only http(s) and mailto links, a click asked through `OpenLink`); its text can be selected and copied |
| `looks.rs` | The type, as the Swift app's: the system font at macOS's sizes. The kit's base is set to 13 points (SwiftUI's `.body`; the kit's own is 16) and kept there when the theme is made anew, so its sizes, counted from the base, fall on SwiftUI's: `text_xs` ≈ `.caption` (10), `text_sm` ≈ `.subheadline` / `.callout` (11.4), `text_lg` ≈ `.title3` (14.6), `text_xl` ≈ `.title2` (16.3); code in Menlo at 12. Buttons and fields of the bars are the kit's `small` (≈ macOS's small controls, 11), not `xsmall`; a section's name is at the body's size with its count smaller (REQ-231) |
| `assistant.rs` | The assistant's pane (side panel or its own window): the conversation, its questions (Escape / ⌘Return from the input), tasks, earlier conversations, Activity; it talks to the one `Talks` of the desk |
| `main.rs` | The program: settings exactly as the command line reads them (`Engine::of_process`), the menu, the first window |

How a window follows its model: the `Workspace` tells a `Watcher` that only sets a flag; a task of the window
looks at the flag every 30 ms, takes the new snapshot and redraws. The same task gives the page its turn (load
when guarded, read what it said, tell it the answers the worker left). Nothing of a command runs on the window's
thread, and a file is read and its pages drawn on a background task.

A native page is the engine's own view over the window: it cannot be under anything GPUI draws. So it is hidden
while a question is asked and released when its tab is left.

The engine's view lives in a surface of its own and can hold the keyboard: a question about something a page asked
(an address it went to) is the system's own alert, which answers Return and Escape whatever holds the keyboard;
the page does not take the keyboard when it appears, and the main window is made key again after a page loads.

The list beside the viewer is in panes the user drags (`h_resizable`); the width and whether the list is closed are
kept per tab as the Swift app's `SplitPanes` names them. A window's frame is kept from the bounds it is opened with
(`window_bounds`), never from `bounds()`, which counts the title bar.

The assistant's program is phase 8: until then `start::CommandAgent` answers only the settings' questions. The
window's tests give `start::start_with` a stand-in program (lines given by hand) and drive the pane through it.

State and what is missing: plan 001, phase 7, and `docs/reference/phase7-checklist.md`.
