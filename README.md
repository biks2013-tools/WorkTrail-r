# WorkTrail-r

[Worktree](../worktree) in Rust: a core and a command line that are separate from every user interface, built for a
GPUI user interface on Linux and Windows and for the SwiftUI app on macOS over the same core.

State: the view logic (`crates/worktrail-view`, phase 6: everything of the app that is not drawing, tested without a window) and all 162 of Worktree's commands (phase 5 added workstreams, the story of a node, meetings, search and check, settings, prompts, skills, the assistant's commands, decks and the web); before that 106: (the tree, nodes, notes, references, the trash, files, documents, working folders, ZIP, mail: saved emails, attachments, mailbox folders, drafts and sending, checked against a stand-in mailbox only; and making Word, Excel and PowerPoint files, PDFs and pictures of pages, and what changed between two versions of a document). A GPUI application (`apps/gpui`, phase 7) runs on macOS with the Project Explorer, every tab of a node with its lists and menus, the sheets, the viewer, the two pages, the Add Emails window, Settings and the assistant's pane (against a stand-in program until phase 8): 476 of the 701 rows of `docs/reference/phase7-checklist.md` are ticked, the rest are in part or only compiled, the differences from the Swift app are decided, and nothing of it was built on Linux or Windows.

    export CARGO_TARGET_DIR=<a folder on a local disk>   # when the project is on a shared volume
    cargo build
    cargo test
    test_scripts/parity.sh        # the same commands to Worktree's CLI and to worktrail, compared (needs node)

- Design: `docs/design/project-design.md`. Order of work: `docs/plans/plan-001-port-to-rust.md`.
- What is ported: `docs/design/project-functions.md`. What is open: `Issues - Pending Items.md`.
- Made from Worktree as recorded in `upstream/worktree.json`.
