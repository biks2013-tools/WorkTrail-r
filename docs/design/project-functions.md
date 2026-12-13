## Commands (162 of 162)

| Group | Ported | Not yet |
|---|---|---|
| The frame | `help`, `--version`, `commands` | — |
| The tree | `init`, `tree`, `scan`, `adopt`, `refresh`, `top add / remove / list`, `search`, `check` | — |
| Nodes | `node add / show / set / rename / move / remove / release / hide / unhide / archive / unarchive / order`, `node claude` | — |
| Notes, references | `note add / show`, `ref add / remove / list` | — |
| The trash | `trash list / restore / delete / empty` | — |
| Files | `file list / mark / hide / unhide / add / mkdir / move / rename / remove / zip / unzip`, `file show` (text, Word, Excel, PowerPoint), `file render`, `file pictures`, `annotate`, `attachment copy` | — |
| Working folders | `work write / list / clear` | — |
| Documents | `doc write / add / list / show / rename / remove / archive / unarchive / move`, `doc folder list / add / rename / remove`, `doc version list / link / unlink / changes`, `doc make`, `doc new`, `doc mail` | — |
| Mail | `email search / peek / folders / add / list / show / checked / hide / unhide / remove / disclaimers / clean / move / inbox / gather / collect`, `email folder list / add / rename / remove`, `attachment list / move / mark / remove / review / archive / unarchive / keep`, `mailbox mkdir / move / rename`, `mail draft / list / show / update / open / send` | — |
| Meetings | `meeting available / link / move / transcript / open / unlink / list / where` | — |
| Workstreams | `workstream detect / pages / pictures / save / clear / hide / unhide / page` (ids of versions the same as upstream's) | — |
| The story | `story sources / save / show / clear / page / export` | — |
| Decks | `deck build / export / shots` (the six named scripts of nbg-design only) | — |
| Skills, prompts | `skill list / show / add / remove`, `prompt list / add / update / remove / off / on` | — |
| The web | `web search` (Tavily), `web read` (public addresses only) | — |
| Settings | `config show / set / unset / check` | — |
| The assistant | `assistant providers / use / test / tools / enable / disable / ask / conversations / conversation / history / move / forget` (they run the assistant's Node program; checked against stand-ins: the real assistant cannot run `worktrail` before phase 8) | — |

Every command of upstream is ported (phase 5, 2026-12-12); the answer `not-ported` is left in the frame for a command a later upstream adds.

## Requirements of its own

| # | Requirement | State |
|---|---|---|
| F1 | The core and the command line are separate from every user interface (design, section 3) | Held by visibility and `tests/layers.rs` |
| F2 | The same data on disk and the same JSON as upstream; keys this program does not know are kept | Checked side by side (943 compared commands; not `assistant …`, `deck …`, `config show / check`, `meeting move`, which upstream's test file holds) and by upstream's own test file (71 of 73 tests; 2 left out by name) |
| F3 | Own names: `worktrail`, `WORKTRAIL_*`, `~/.tool-agents/worktrail/` | Done |
| F4 | A GPUI user interface for Linux and Windows | Far on, not done (phase 7, 2026-12-13): `apps/gpui` runs on macOS with every screen of the Swift app (the Project Explorer, all tabs of a node with their lists and menus, the sheets, the viewer, the two pages, the Add Emails window, Settings, the assistant's pane against a stand-in program); 476 of the checklist's 701 rows ticked; the differences from the Swift app decided; not built on Linux or Windows |
| F5 | The same core for the SwiftUI app: first the command's JSON, then UniFFI | Not started (phase 9) |
| F6 | The assistant: the Node program first, in Rust as the last phase | Not started (phase 8) |
| F7 | Time and ids come from ports, so that a test can fix them | Done (`Clock`, `Ids`) |
| F8 | Nothing is replaced and nothing is erased except by `trash delete / empty --confirm` | Tests in `tests/tree_rules.rs` |
| F9 | Everything of the app that is not drawing is written once, without a window, over the commands' JSON (`worktrail-view`; design section 5) | Done in phase 6 (173 tests); the assistant's program and everything drawn are phases 8 and 7 |
| F10 | A link read in an email is given to the system only when it is http(s) or mailto | The guard is built and tested (`Workspace::open_link`, `places::openable_link`; new against upstream, Worktree BUG-048); it holds in the app only when phase 7 opens every link through it |
