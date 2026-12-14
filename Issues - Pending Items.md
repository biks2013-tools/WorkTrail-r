# Issues - Pending Items

## Pending

- 2026-12-14 — Worktree's changes since the port (P-280, WP-005). The tag `worktrail-r-base` in `../worktree` marks
  the commit WorkTrail-r was built from (`4c842c0`); review from it with `git -C ../worktree log worktrail-r-base..`
  and `git -C ../worktree diff worktrail-r-base`. The port also read uncommitted changes on top of that commit, which
  the tag does not hold: `upstream/worktree.json` keeps the hash of every ported TypeScript file as read. On
  2026-12-14 five differ from it (`src/documents.ts`, `src/main.ts`, `src/settings.ts`, `src/store.ts`,
  `test/cli.test.ts`), and `src/groups.ts` and `app/Sources/WorktreeKit/LogicalFolders.swift` are new and
  uncommitted. The Swift app's files that the GPUI app and `worktrail-view` were ported from have no hashes there,
  so their changes since are seen only in the diff against the tag (several are modified and uncommitted now).

1. **Decisions A3, A5 and A6 go ahead on the proposals, not on a decision** (`docs/design/project-design.md`,
   section 12): Windows on GPUI, the set of dependencies, `runtime_shaders` on this machine. A1, A2 and A4 were
   decided on 2026-12-12.
2. **The build folder cannot be on the shared volume.** Found 2026-12-12: with the project on a VirtioFS share,
   `cargo build` fails for real crates (`failed to map object file … memory map must have a non-zero length`).
   `CARGO_TARGET_DIR` (or `build.target-dir` in an uncommitted `.cargo/config.toml`) must name a local disk. The
   local disk of this machine had 14 GB free; a GPUI hello window takes 1.8 GB.
3. **Xcode's Metal Toolchain is not installed on this machine** (still so on 2026-12-12: `xcrun metal` fails).
   GPUI's default build needs it (`xcodebuild -downloadComponent MetalToolchain`); `gpui-kit` 0.13.0 turns
   `runtime_shaders` on itself and builds without it. Decision A6.
5. **Version ids depend on the PDF reader** (section 6): a tree whose workstreams were detected with PDFKit gets
   other ids with another reader. Known from `../worktree-node-tools`; not solved.
6. **Two programs writing one tree**: the last writer wins, as upstream. A lock between processes is not designed.
7. **Upstream has uncommitted work** (P-239, `doc version changes --pair`) on top of commit `4c842c0`. The baseline
   must be taken from the files, with their hashes, not from the commit alone.
8. **WorkTrail is a name in use** by a commercial time-tracking service (Worktree OTH-090). The user chose
   WorkTrail-r knowing it; to look at again before anything is published.

9. **Deviation from upstream, kept on purpose**: `node add` under a project collection whose folder is outside the
   root answers the node's path in the tree ("Outside/Part"); upstream answers the folder's path from the root
   ("../out/Outside/Part"; Worktree BUG-042). To take out when upstream is fixed, with a step in the side-by-side check.
10. **Messages of failed file operations differ from upstream.** Upstream prints Node's text ("EACCES: permission
    denied, scandir …"), this program the system's through Rust. The kind (`internal`) and the exit code are the same.
11. **Paths are handled as text with the system's separator**, as upstream. Windows (drive letters, both separators)
    is not looked at yet (phase 10).
12. **The order of names** is ICU's root collation (`icu_collator`); upstream uses Node's `localeCompare` in the
    user's language. Checked equal on a list of Greek, Latin, accented and numbered names (the side-by-side check);
    a language with its own tailoring (Swedish, for one) could differ.
13. **The help text and the table of commands are taken from upstream's built program** with the names changed
    (`crates/worktrail/src/help.txt`, `commands.json`): made by hand with `node dist/src/main.js help | sed …`.
    A tool that takes them again and says what moved upstream (as `worktree-node-tools upstream status`) is not written.
14. **The side-by-side check needs Node and upstream built**; `cargo test` alone does not run it (`test_scripts/parity.sh`).
15. **No registers and no hooks of its own yet**: the requests about this project are registered in Worktree's
    `registers/` (from P-245). To decide when the work moves here.
17. **A ZIP file made by `file zip` is not the same bytes as upstream's, and not always the same size**: the
    files in it are deflated by `miniz_oxide`, upstream's by zlib. Both unpack to the same files. The `size` in
    the answer of `file zip` can differ for files that compress.
18. **`file show` cuts text by UTF-16 units, as upstream.** When a cut falls inside a character outside the basic
    plane (an emoji), upstream's JSON carries half of it ("\\ude00"); this program writes U+FFFD in its place.
    The offsets and `next` are the same.
19. **The reasons a damaged ZIP file is refused with are this program's words** where upstream's are Node's
    ("it unpacks to more than the archive says", "the file ends before its directory does"). The kind is the same.
20. **Two things removed by one command can share a millisecond** in this program (it is faster), and then
    `trash list` gives them in the folder's order. The side-by-side check compares the trash in one order
    (`in_one_order`) for that reason. Not a difference of rule: upstream does the same on a tie.
21. **The Office reader is checked on files made for the check, not on files Word, Excel or PowerPoint saved.**
    The patterns are upstream's and the answers were the same on those files; a real document may hold what
    they do not (the check has no such file, because the user's documents are not used for tests). To do: run
    both programs on a few documents the user picks.
22. **A character reference to half of a pair** (`&#xD83D;` alone) becomes U+FFFD in the Office reader; upstream
    keeps the half. Files that Office saves do not hold one.
23. **A copy that fails half way leaves nothing** under the name it took (`copy_new`); upstream's exclusive copy
    was not checked for what it leaves in that case.
24. **Mail was checked against the stand-in mailbox only** (upstream's, of its tests), never against m365mail or a
    real mailbox, by decision: no real mailbox is touched while the program is built. What m365mail answers and
    the stand-in does not (other fields, other failures, many folders and messages) is not checked. To do, with
    the user: a first run against the real mail command on a test node, reading commands first.
25. **The answers of the mail commands are JSON objects, not types of the contract** (design, section 13). To be
    typed when `worktrail-ffi` is built.
26. **The mailbox is asked one thing at a time**; upstream asks four at a time in `email gather / collect` and
    `email search --not-in`. The same calls, in order; slower on a large folder. The side-by-side check compares
    the calls sorted for that reason.
27. **Words of a failure that are Node's own are this program's**: a mail command that cannot be started for a
    reason other than "not found", and an answer that is not JSON ("its answer was not JSON"). When a signal ends
    the mail command both say "it ended with code null".
28. **`email checked --at` accepts the forms upstream documents** (a day; a time with `T` or a space, with or
    without seconds, a fraction and a zone) and refuses the others. Upstream gives anything else to JavaScript's
    `Date`, which accepts more (names of months, for one). The documented forms give the same moment in both
    (checked in Europe/Athens).
29. **JavaScript's patterns are rewritten for the `regex` crate** in the disclaimers and the review (`js_re!`:
    `\s` as JavaScript's class, `\b` and `\d` for ASCII only, `.` and `^` with `\r`). Checked on upstream's test
    texts, a text with CRLF and Greek notices; a text outside those can still differ.
31. **The review of attachments groups copies by SHA-256**, upstream by SHA-1. Not seen in any answer.
32. **A send is cancelled by TERM only as far as the mail command cancels on it.** INT and HUP are passed on as
    they came (as upstream does), and the stand-in mail command ends at once on them: nothing is sent, and the
    command reports a failure of the mail command, not a cancellation. Run against upstream the same way on
    2026-12-12: the same for all three. What m365mail itself does on INT and HUP was not checked.
33. **Upstream bug carried over as it is** (Worktree BUG-044): the Greek external-email banner rules end in `\b`,
    which JavaScript reads for ASCII letters only, so a banner whose last word is Greek and is followed by a space
    is not found. Ported the same (`(?-u:\b)`) so that the two programs agree; to be fixed in both together.
34. **`file show` does not read PDF, old Word or RTF**, though plan 001 listed it for phase 4. Upstream's command
    refuses them too ("PDF files are not read by the CLI yet"); the wider reader is the assistant's
    (`agent/src/content.ts`). Left as upstream's command; the wider reader is moved to phase 8. To decide if the
    command should read more than upstream's before that.
35. **LibreOffice was never run**: it is not on this machine. `file render`, and the pictures of Word and
    PowerPoint files, were checked against a stand-in (`test_scripts/fake-soffice.sh`) that gives a sample PDF.
    To do on a machine that has it: `file render` of a real .docx and .pptx by both programs.
36. **Pictures and PDFs go through the programs upstream runs** (`qlmanage`, `osascript`), not PDFKit called
    directly and a Rust SVG renderer (design, sections 6 and 13). So `file pictures`, the text of a PDF and SVG
    pictures in `doc make` work on macOS only, as upstream's. To do with phases 7 and 9.
37. **Files made by `doc make` and `doc new` are not the same bytes as upstream's**: the parts are the same text,
    in the same order, but deflated by `miniz_oxide` (and a drawn SVG's PNG is packed again by it: the same
    pixels). The `size` in the answers differs; the side-by-side check leaves sizes out for these commands
    (`Loose`) and compares the parts (`Office`). The program's name in a file is "worktrail" / "WorkTrail" where
    upstream writes "worktree" / "Worktree" (`dc:creator`, the theme's name).
38. **The reason a text is refused as JSON is this program's reader's** ("The workbook is not valid JSON:
    expected ident at line 1 column 2") where upstream's is V8's ("Unexpected token 'o', …"). A number too large
    for a double (`1e400`) is refused by both, in other words: upstream reads Infinity and says "Cell A1 of sheet
    "A" is not a finite number.", this program's reader says "number out of range". Both seen on temporary
    folders; neither is in the side-by-side check.
39. **A page list with a number past 2^53** (`--pages 99999999999999999999`) is refused as a bad list here.
    Upstream never answers: its loop adds 1 to a number that no longer changes (Worktree BUG-045, seen on a
    temporary folder: no answer in two minutes). Not carried over.
40. **The reasons a program of the machine failed are its own words or this program's** where upstream gives
    Node's ("Command failed: …") when the program wrote nothing: Quick Look that fails or takes more than a
    minute, `osascript` that takes more than five. The kinds are upstream's (`render`), but a failed Quick Look
    is `internal` here.
41. **The Office files and the PDFs of the checks were made for them**: the made files were compared with
    upstream's but never opened in Word, Excel or PowerPoint by this work, and the sample PDFs are four written
    by hand and two printed by macOS from Greek and English texts (`crates/worktrail/tests/samples/`). The
    user's documents are not used for tests. To do: open a made file of each kind in Office; run
    `doc version changes` by both programs on a few PDFs the user picks.
42. **`doc version changes` keeps the text of pages per program**: the cache names differ (item 2 of the
    deviations in design 13), so a tree first read by upstream is read again by this program.
44. **Numbers in JSON are now read exactly** (`serde_json`'s `float_roundtrip`, turned on 2026-12-12 for the
    whole workspace; no crate more). Before it a number of 17 digits could be read one unit off
    (`1.2345678901234567e-7` gave …68 where JavaScript gives …66), which changed a cell of a workbook; found by
    the vectors. It also holds for a number in a `node.json` key this program does not know.
45. **The real assistant cannot run `worktrail` before phase 8.** Upstream's agent runs the command line as
    `node <cli>`; `worktrail` is not a Node program. The `assistant …` commands were checked against stand-ins
    only (upstream's tests with their stand-in agent). Until the agent is given a way to run a program, an
    assistant started through `worktrail` would work the tree through upstream's CLI or fail.
46. **No page was ever read over HTTPS.** The one read tried while building (`https://example.com`, temporary
    HOME) stopped at the certificate: `UnknownIssuer`, as a network that inspects TLS gives. `web read` trusts
    Mozilla's roots (`webpki-roots`, with `ureq`'s `rustls`), not the macOS keychain; upstream trusts Node's
    bundled roots and was not tried. To decide with the user: stay as upstream, or take the system's trust
    store (`ureq`'s `platform-verifier`, one crate more to vet). `web search` was never called (no key read).
47. **`WORKTRAIL_APP_NODE` is a setting upstream does not have** (upstream runs the assistant's program and the
    deck scripts with the Node it runs in). Required, no fallback; asked for only when a command needs it. The
    Swift app pointed at `worktrail` must have it set (`config set`).
48. **Differences of phase 5 from upstream, none seen in an answer of the checks:**
    a transcript's rows without a time keep their places while the timed ones are sorted (upstream leaves the
    order to V8's sort with a comparator that is not an order); `dates::parse_ms` reads ISO dates and times
    only, where JavaScript's `Date` reads more forms; a program that cannot start is worded
    `spawnSync <program> ENOENT|EACCES|ETIMEDOUT` and other failures in Rust's words; no 64 MB cap on a
    script's output; the temporary folder of a deck is `worktrail-deck-<pid>-<nanos>-<n>`; `deck shots` sorts
    the pictures' names before ordering by slide; the web: the address is checked before the connection is made
    to the checked addresses only (upstream checks inside the connection's lookup), failures of a read are in
    `ureq`'s and the system's words, the 25 s deadline does not bound the name lookup, half of a surrogate pair
    written as an entity becomes U+FFFD, the search sends only Authorization, Content-Type, Content-Length and
    Host, a port above 65535 in a test address is a `config` error, and addresses go to the HTTP library as
    `http::Uri`, stricter than WHATWG (no case found).
49. **`ureq`'s resolver is replaced through its `unversioned` API**, which is outside its promise of stable
    versions: the lock file holds it; an upgrade of `ureq` needs a look at `crates/worktrail-platform/src/web.rs`
    and `tests/web_port.rs`.
50. **An email.json without `to` is read here and stops upstream** (`search`: "email.to is not iterable";
    `story sources`: "Cannot read properties of undefined (reading 'map')"; Worktree BUG-046). Found by the
    side-by-side check on an email written by hand in an earlier step; the steps of phase 5 keep away from it.
51. **The two HTML pages speak to the app as `messageHandlers.worktree`** (upstream's name), because their script
    is upstream's own and the app that shows them is upstream's. A user interface of this project that shows
    them must register that name, or the templates get a name of their own then. **Answered in phase 7**: the
    templates stay upstream's, and the page view replaces the name with `window.worktrailBridge` when it serves a
    page (design 7.2). A change of the script's wording upstream would leave the page without its bridge: the
    test `a_page_may_go_nowhere_but_to_its_own_files` holds the two forms that are replaced.
52. **Version ids were compared on files made for the checks**: 92 seeded sets through upstream's `lineage`, and
    six PDFs and a PowerPoint file side by side. Not on the user's documents: that is the first run on real data.
53. **At the application's level `prompt update` and `prompt remove` work here and change nothing upstream**
    (Worktree BUG-047: upstream compares the prompt it found with the prompts of a second reading of the file,
    which are never the same objects, so an update without a new name answers "already has a prompt" and a
    removal or a rename leaves the file as it was). A deliberate difference: the port does what the command
    says. The side-by-side check compares these two at a node's level only.
54. **Not compared side by side, held by upstream's own test file only** (`test_scripts/upstream-tests.mjs`):
    `assistant …` and `deck …` (they need stand-ins the side-by-side check does not have), `config show` (one
    setting more here: item 47), `config check` (it looks at the machine), `meeting move`, and `node claude` by
    cmux and herdr (side by side only Ghostty's dry run).

55. **The view logic reads the commands' JSON, not typed operations** (phase 6; design 3.3 and 5 corrected). A
    change of a command's JSON needs the matching change in `worktrail-view::models`, as upstream's rule for
    `Models.swift`. Three shapes are read from fixtures only, never from a real answer in a test: `attachment
    review`, `assistant tools`, the assistant's catalog.
56. **Left to the application (phase 7)**: the adapter from `worktrail::Engine` to `worktrail-view`'s `Commands`
    (the tests have one in `tests/common/mod.rs`); the timers (0.4 s before `send_view`, 5 s for `tick`, the
    coalescing behind `refresh_soon`); the clipboard, the panels, opening what `Open` names, and **every link opened only through
    `Workspace::open_link`** (the guard of http(s) and mailto is there alone; `email_text` gives links of any
    scheme); where `FileStore`
    keeps the preferences. **Left to phase 8**: what is behind `Agent` and `Transport` (starting the assistant,
    the catalog, the model test) and a reader of RTF and old Word files (one ignored test).
57. **Known differences of `worktrail-view` from the Swift it was ported from**: text is compared byte for byte
    where Swift compares by canonical equivalence; `MailboxFolder::matching` ignores width and reads œ as oe where
    Foundation does not (one ignored test; `unicode-normalization` could close it); a pasted file's dated name
    before 1582 (one ignored test); the ten parts of a node are read one after the other, not at once; the
    patterns of `email_text` are compiled at every call.
58. **Ported as upstream has them, though odd** (found by reading the Swift for the port; none changed here
    except the first, which is guarded where a link is opened): the Safe Links unwrapping accepts any target,
    also `javascript:` (Worktree BUG-048); a hot key written with a named key's symbol is read as a character key (BUG-049);
    `Markdown.pieces` can loop with a paragraph limit under 4 bytes (BUG-050); times of conversations and of documents are compared as text; a
    `refused` event of the agent is not shown (not a defect: the agent prints it only when no app is there); a past conversation's time is read only with fractions of a second.
59. **The tests of `worktrail-view` need node and, on macOS, start `osascript`**: `workspace.rs` and `desk.rs` run
    upstream's stand-in mail command (`fake-mail.cjs`) through the real `ProcessMail`, and the two pages read the
    pages of a saved PDF through the real `Machine` (PDFKit), all on the temporary tree. So `cargo test` no longer
    passes on a machine without node, and these tests were never run on Linux (where `Machine` has no PDFKit).
    Nothing of the user's is read: the settings, the home and the tree are the test's own.

60. **Phase 7's three checks were run on macOS only.** No Linux machine here: Greek input, the page with the
    network blocked and the PDF's page in view are all open on Linux (plan 001, phase 7), and nothing of the
    application was built or seen there. On Linux and Windows the page view shows no page at all (its two guards
    of the engine are written for WebKit on macOS only); that is a refusal on purpose, not a missing feature to
    work around.
61. **The application's dependencies carry 9 RustSec warnings, no vulnerability** (`apps/gpui/Cargo.lock`, 956
    crates, 2026-12-12; the output is in `docs/reference/phase7-checks/cargo-audit-2026-12-12.txt`). Unmaintained:
    `instant` 0.1.13 (RUSTSEC-2024-0384), `paste` 1.0.15 (2024-0436), `proc-macro-error` 1.0.4 (2024-0370),
    `rustls-pemfile` 2.2.0 (2025-0134), `ttf-parser` 0.25.1 (2026-0192), `zbus_names` 4.3.5 (2026-0371),
    `zvariant` 5.15.1 (2026-0370), `zvariant_derive` 5.15.1 (2026-0372). Unsound: `glib` 0.18.5 (2024-0429; GTK,
    Linux only). All come through `gpui-kit` and `wry`; none can be replaced from here. The rule asks for zero
    advisories and blocks on HIGH: there is none of that kind, so the work went on, **but "zero" no longer holds
    for the application and this is the user's to accept or not**. The command line's own lock is apart and
    clean (128 crates, no advisory). To look at again at every upgrade of `gpui-kit`.
62. **The page view's fifth guard is a private switch of WebKit** (`_setPeerConnectionEnabled:`). It is asked for
    by name and the page is not shown when the system does not answer to it. A macOS update can take it away;
    then the narrative and the workstreams stop showing in this application until another way is found.
63. **Not measured for the page view**: DNS lookups (a page that only resolves a name). The rule list blocks the
    request that would follow; whether the lookup itself happens was not seen.
64. **Upstream's `HTMLView` was not checked against WebRTC or `preconnect`.** Its rule list blocks http, https,
    ws, wss and ftp requests. In this project's check a list of that kind stopped `preconnect`, and did not stop
    WebRTC's UDP. Read, not run against upstream's app: Worktree BUG-051.
65. **Greek dead keys were not exercised** (the tonos typed before the vowel on a Greek layout): the check typed
    whole characters. To try by hand in the running application.
66. **Phase 7 (the GPUI application) is not done** (plan 001; Worktree REQ-225, REQ-227). On 2026-12-13 every one
    of the checklist's 701 rows has a state: 609 ticked (seen or tested; 72 of them still name a small part only
    compiled), 67 "part", 25 "compiled"; 108 window tests (REQ-229, step 1, in progress). What keeps it open: the
    rows sorted in the checklist's "Remaining after step 1" (closable by a test; to be seen live; not runnable
    here or waiting for a decision), and these:
    - **The differences from the Swift app were decided** (Worktree OTH-099, 2026-12-13): six accepted as they are,
      the others done (REQ-228). What remains in "part" is what a row still lacks (a status capsule in the Explorer,
      the hints' ⓘ, git and external marks, code without colours or line numbers), each named in its row. The reader
      of a conversation and the long Markdown file were done (REQ-229, BUG-065).
    - **Linux comes after** (Worktree OTH-101, 2026-12-13): phase 7 closes on macOS; then the three checks and the
      checklist on Linux, before phase 8.
    - **Not run at all, on purpose**: the acts that start another program (cmux, Claude Code, untype studio, a
      meeting's "Join", "Open in Outlook"), the system's open and save panels, Finder; Linux (no machine here).
    - **A PDF's text is not selectable** (its pages are pictures; accepted, OTH-099).
    - The rows marked "compiled": drawn and wired, not yet run by a test or seen.
67. **The application is not in the layering test.** `crates/worktrail-core/tests/layers.rs` checks the core and
    the view logic; that `apps/gpui` reaches the tree only through `Commands` (no `worktrail_core::ops`, no file
    of the tree read by itself except to show the file a command named) is held by reading only.
68. **`wry` is held at 0.57.4** by `gpui-webview` 0.13.0; 0.58.2 is the newest. No advisory on either.

## Dependency vetting log

Vetted 2026-12-12. The versions were chosen from the stack research (`docs/reference/research-gpui-rust-stack.md`)
and written into the manifest; after that, on the same day and before anything else was built on them, each was
confirmed to be the latest stable on crates.io (`cargo info`) and `cargo audit` ran on the lock file (63 crates,
RustSec database of 1641 advisories): no advisory.

| Crate | Version | For | Notes |
|---|---|---|---|
| `serde` | 1.0.230 | the contract's types | — |
| `serde_json` | 1.0.157 (`preserve_order`, `float_roundtrip` since phase 4) | reading and writing JSON with the keys' order kept | Three advisories in 2026 below 1.0.157 |
| `unicode-normalization` | 0.1.26 | one Unicode form for names (NFC) | — |
| `icu_collator` | 2.4.1 | the order of names, as upstream's `localeCompare` | Brings ICU4X's data crates (most of the 63) |
| `getrandom` | 0.4.4 | random bytes for ids | — |
| `miniz_oxide` | 0.9.1 | inflate and deflate for ZIP files (`worktrail-office`) | Pure Rust; latest stable; `cargo audit` on 66 crates: no advisory |
| `regex` | 1.13.2 | upstream's patterns in the Office reader (`worktrail-office`) | Latest stable (`cargo info`); brings `regex-automata`, `regex-syntax`, `aho-corasick`, `memchr`; `cargo audit` on 70 crates: no advisory |
| `libc` | 0.2.191 | passing TERM, INT and HUP on to the mail command while a send waits (`worktrail-platform`, unix only) | Vetted 2026-12-12. Was already in the lock file under `getrandom` and `jiff`; the latest stable (1.0 is only an alpha); `cargo audit` on 71 crates: no advisory. The only `unsafe` of the project is its three calls (`signal`, `kill`) |
| `jiff` | 1.1.1 | times; the user's time zone for the heading of a note | Chosen over `chrono`, which RustSec marks unmaintained (RUSTSEC-2026-0543) |
| `url` | 2.5.9 | reading addresses of the web as WHATWG does (`web read`, the address of an email in Outlook on the web) | Vetted 2026-12-12; latest stable |
| `encoding_rs` | 0.8.44 | the text of a page in the encoding it names (`web read`) | Vetted 2026-12-12; latest stable |
| `ureq` | 3.6.0 (`default-features = false`, `rustls`) | HTTP for `web search` and `web read` (`worktrail-platform`) | Vetted 2026-12-12; latest stable. A network library: no proxy from the environment (`.proxy(None)`), cookies not compiled in, redirects not followed by it (the core follows and checks each), its own headers off. Brings `rustls` 0.23.49, `rustls-webpki` 0.103.17, `aws-lc-rs` 1.20.0, `webpki-roots` 1.0.12, `ureq-proto` 0.7.2, `http` 1.6.0 |
| `flate2` | 1.1.11 | gzip and deflate answers of a page (`worktrail-platform`) | Vetted 2026-12-12; latest stable |
| `brotli-decompressor` | 6.4.2 | brotli answers of a page (`worktrail-platform`) | Vetted 2026-12-12; latest stable. After these five: `cargo audit` on 126 crates, no advisory |
| `unicode-segmentation` | 1.14.0 | whole characters (grapheme clusters) where the Swift counts `Character`s: cutting long text, the part in view (`worktrail-view`) | Vetted 2026-12-12; latest stable (`cargo info`); no dependencies of its own. After it: `cargo audit` on 128 crates, no advisory |

The application's own workspace (`apps/gpui`), vetted 2026-12-12 before entering its manifest: built first in a
scratch crate, `cargo info` for the latest stable, `cargo audit` on the lock (956 crates: no vulnerability, 9
warnings, item 61).

| Crate | Version | For | Notes |
|---|---|---|---|
| `gpui-kit` | =0.13.0 (default features; `test-support` for the tests) | the user interface: GPUI (as `gpui-pre` 0.3.16) and its components | Latest stable. Apache-2.0. Before 1.0, so pinned exactly (`=`, not the caret the rule asks for: a caret would take 0.13.x releases that can change the API; the same for `gpui-webview`). A browser-sized tree: 890 crates of the 956 |
| `gpui-webview` | =0.13.0 | the page view | Latest stable. Calls itself experimental. An embedded engine (the system's WebKit, not one shipped) |
| `wry` | 0.57.4 | the page view's protocol, handlers and macOS extensions | The version `gpui-webview` 0.13.0 needs; 0.58.2 is newer (item 68) |
| `objc2` 0.6.5, `objc2-foundation` 0.3.2, `objc2-web-kit` 0.3.2, `block2` 0.6.2 | macOS only | WebKit's rule list and the switch for peer connections | Latest stable each; already in the build through `wry` at the same versions |
| `serde_json` 1.0.157, `jiff` 1.1.1 | — | as in the command line | Vetted above |

Not in any manifest: `gpui` 0.3.0 and `gpui_platform` 0.3.0, built once in a scratch folder (spike, removed).

## Completed

- 2026-12-14 — REQ-234: the Project Explorer is put away and brought back by a button too, not only by ⌘B and
  View ▸ Show / Hide Project Explorer. The button is the lists' chevron, on the Project Explorer's line (only while a
  node is shown: with none the explorer is always drawn), and while it is away a 22-pt strip at the left holds the
  button that brings it back. The three do one thing, `Shell::toggle_explorer` (kept as `view.explorer.hidden`);
  the chevron's look is one function for the lists and the explorer (`fold_button` in `apps/gpui/src/shell.rs`).
  Test `smalls::the_project_explorer_is_put_away_and_brought_back_by_its_button`; window tests 110 pass.

- 2026-12-14 — REQ-233: the fold of a list sits on the splitter line while the list is shown (centred on it, drawn
  after the splitter with `deferred` so that the line does not cross it and its left half takes the click), and to
  the left of the line while the list is closed (the strip lost its own line: the viewer's is the splitter's).
  `apps/gpui/src/shell.rs` › `Shell::beside_list`; the room left for it beside the list is `FOLD_ROOM` (18).
  Seen in the isolated run; window tests 109 pass.

- 2026-12-14 — BUG-072 (the buttons that close the lists of Files, Documents and Emails were missing): the GPUI app
  had only a "Hide List" word in the header of what is shown beside the list, so with nothing chosen there was no
  button, and a list closed while its item was then closed could not be brought back. Upstream's fold
  (`SplitMemory.swift` › `SplitPanes.fold`) is now drawn in the split itself (`apps/gpui/src/shell.rs` ›
  `Shell::beside_list`): a chevron at the top of the divider, and a 22-pt strip with it while the list is closed.
  The list opened again kept the resizable panel's old size and came back at its least width (BUG-073): the split is
  named apart while closed, so it starts over from the kept width. Tests: `smalls::the_list_can_be_closed_and_opened_with_nothing_shown_beside_it`
  (new) and the two older ones with the button's new labels. The width after opening again is checked only in a
  live run: the test window kept it even without the fix. The icons themselves were not missing: a build made by
  `cargo test` and one by `cargo build` both draw them.

- 2026-12-12 — Item 4 (text in the GPUI spike was not seen): Greek text is drawn and typed in a `gpui-kit` window
  (plan 001, phase 7, first check; macOS). What is left of it is items 60 and 65.
- 2026-12-12 — Of item 56, in `apps/gpui`: the adapter from `Engine` to `Commands` (`engine.rs`), where
  `FileStore` keeps the preferences (`~/.tool-agents/worktrail/app-preferences.json`), opening what `Open` names.
  Still open from it: the three timers, the clipboard, the panels beyond the folder chooser, and links of emails
  (none is drawn as a link yet, so nothing opens one; when they are, only through `Workspace::open_link`).

- 2026-12-12 — Phase 0 and phase 1 of plan 001: the workspace, the contract, the core's foundation and tree, the
  command line with 26 commands. Checked by 15 Rust tests and the side-by-side run against upstream.
- 2026-12-12 — Phase 2, first part: the trash (`trash list / restore / delete / empty`), with `attachmentRestored`
  of `emails.ts`. 30 commands; 16 Rust tests; 153 commands side by side. The comparison found one difference in
  what was already ported (`node show` printed `from` and `sent` as null for an email that has neither; upstream
  leaves them out), now fixed.
- 2026-12-12 — Phase 2, the rest: files, notes on files, working folders, files from outside, documents (folders,
  lines of versions, History), ZIP files, `file show` (text, Word, Excel, PowerPoint). 63 commands; 27 Rust tests; 372 commands side by
  side with upstream, with the same answers, exit codes and files.
- 2026-12-12 — Phase 3, mail: saved emails (add, search, peek, list, show, hide, remove, checked), disclaimers,
  the user's folders for emails and attachments, attachments (list, mark, move, remove, review, History), a node's
  mailbox folder with `gather` and `collect`, mailbox folders (mkdir, move, rename), drafts and sending, `doc mail`.
  38 commands (101 in all); the `Mail` port and the crate `worktrail-platform`. 31 Rust tests (3 on the rules of the
  mailbox), 634 commands side by side with upstream (251 of mail, against the stand-in mailbox: the same answers,
  exit codes, files and calls to the mailbox), and the test that stopping a send cancels it.
- 2026-12-12 — Phase 4, making and reading documents: `doc make` (Word from Markdown, Excel and PowerPoint from
  JSON, with pictures and diagrams), `doc new`, `file render`, `file pictures`, `doc version changes`. 5 commands
  (106 in all); the writers in `worktrail-office`, the ports `Svg`, `Renderer`, `Pdf` and `Machine` in
  `worktrail-platform`. 42 Rust tests, 5 on the rules with fakes; the writers against vectors taken from upstream's built code (`tests/ooxml_vectors.rs`): 49 made files with the same parts as text (618 parts), 103 refusals with the same message, and 4,000 texts, 2,500 Markdown documents and 400 diagrams drawn from a seed, each compared by a sum. 772 commands side by side with upstream (146 steps of this phase, 125 of them calls of the five commands), 8 made files compared part by part, the text of the pages of four PDFs the same in the answers of `doc version changes` (two written by hand, two printed by macOS from Greek and English text), and 7 pictures of pages the same byte for byte. No new dependency (`serde_json` now with `float_roundtrip`).
- 2026-12-12 — Phase 5, workstreams, the story and the rest of the command: `config` (4), `assistant` (12),
  `node claude`, `skill` (4), `prompt` (6), `meeting` (8), `search`, `check`, `deck` (3), `web` (2), `workstream`
  (8), `story` (6). 56 commands (162 in all: item 16, "56 commands answer `not-ported`", is gone, with items 30
  and 43). The ports `Programs` and `Web`; the two pages from upstream's own style and script
  (`extract-page-templates.mjs`). Upstream's whole test file against `worktrail`: 71 of 73 pass, none fails, 2
  left out by name. 66 Rust tests (vectors of the web and of the lineage, links and story text from upstream's
  built code; rule tests of decks, the web and the story's page). 943 commands side by side with upstream (164 of
  this phase), eight pages the same to the letter.  Found in upstream on the way: Worktree BUG-046, BUG-047. `cargo clippy --all-targets`: no warning; `cargo audit`: none.
  Found on the way: upstream's own tests showed that a path of an attachment written through the email's folder
  and back ("../<folder>/attachments/x") was not tidied here (upstream's P-188); fixed in `emails.rs`
  (`tidy_path`).
- 2026-12-12 — Phase 6, view logic: the crate `worktrail-view` (about 11,900 lines) and the command line as a
  library (`worktrail::Engine`). Of upstream's 68 `WorktreeKitTests`: 54 carried whole, 1 in part, 13 gone with
  what holds them now (the table in plan 001). 173 tests in the crate, 3 ignored with their reasons; `layers.rs`
  holds the crate to the core and the contract. The gates after the last change: `cargo test` 237 passed, none
  failed, 5 ignored; `cargo clippy --all-targets` no warning; `cargo audit` (128 crates) none; upstream's test
  file 71 of 73, none fails; the side-by-side check passes. No window was built and no assistant was started.
  Found in upstream on the way: Worktree BUG-048, BUG-049, BUG-050.
