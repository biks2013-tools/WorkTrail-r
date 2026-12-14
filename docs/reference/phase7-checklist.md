# Phase 7 checklist: every screen and action of the Swift app, against the GPUI app

Plan 001, phase 7, "Done when: a checklist of every screen and action of the Swift app is ticked against the GPUI app on a
scratch tree". The rows were read from upstream's `app/Sources/worktree-app/` on 2026-12-12 (28 files); the last column is
the state of `apps/gpui`:

- **seen**: seen working in the running application, on macOS, on a scratch tree;
- **tested**: covered by a test of `apps/gpui/tests` (a window without a screen, the real commands on a temporary tree);
- **compiled**: written, never run by anything;
- **part**: only some of the row, with what is there or missing in brackets;
- empty: not there yet.

A row is **ticked** when its last column starts with "seen" or "tested": everything the row asks was run, by a test at
least, and what is only drawing was seen. A row that starts with "part" or "compiled" is not ticked; what is missing or
was never run is named in it. The phase is done when every row is ticked, or names a difference that was decided
(something this window system does not have, said in the row).

State on 2026-12-13 (REQ-229, step 1 in progress; counted by the last column): 609 ticked, 67 part, 25 compiled,
0 empty, of 701; 108 window tests. Of the ticked rows, 72 still name a small part that was only compiled: see
"Remaining after step 1" at the end, where that and the other open rows are sorted. None of them was seen on Linux: by the user's decision (OTH-101) Linux is checked after phase 7 closes on macOS. The differences from the Swift app were decided on
2026-12-13 (end of this file).

Source: `app/Sources/worktree-app/` (28 files). Columns: `#` id · what the user sees or does · Swift source (file › type/function) · the model call it ends in (`AppModel` = `model`, `AssistantModel` = `assistant`, `Desk.shared` = `Desk`), or "drawing only".

Hot-key action names are the `ShortcutAction` cases (`WorktreeKit/Shortcuts.swift`); the key itself is the user's choice (Settings ▸ Hot Keys).

## 1 Windows and menus

| # | Screen or action | Swift source | Model call | GPUI app |
|---|---|---|---|---|
| W-01 | Main window "Worktree": one per window id, each with its own model; default size 1180×760; min width 900 (1300 while the assistant is a panel), min height 560 | WorktreeApp.swift › `WorktreeApp`, `MainWindow` | `Desk.model(for:)`, `Desk.nextWindow()` | tested (one model a window; 1180×760 to begin with, at least 900×560; at least 1300 wide while the assistant is in its panel) |
| W-02 | Main window on appear: registers itself, starts its model, restores the node it was on (scene storage `view.selection`) if that node still exists | WorktreeApp.swift › `MainWindow.task` | `Desk.appeared(id)`, `model.start()`, `model.selection =` | tested (registers itself, starts its model, comes back on the node it was on if the tree still has it; by the window's id, in the preferences) |
| W-03 | Window title = selected node's title, else "Worktree"; subtitle = the tree's root path | WorktreeApp.swift › `MainWindow.navigationTitle`, `RootView.navigationSubtitle` | drawing only | seen, tested (the title is "<node> — <tree folder>"; no subtitle, as decided: OTH-099) |
| W-04 | Closing a main window also closes its assistant window and its Add Emails window | WorktreeApp.swift › `MainWindow.onWindowClose` | `Desk.closed(id)` | tested (Add Emails, the assistant's own window) |
| W-05 | Window "Worktree Assistant" (owned by a main window; 480×720, min 380×420; not restored by macOS); closing it while placement is `.window` sets placement to hidden | WorktreeApp.swift › `assistantWindow`, `OwnedWindow` | `model.assistantPlacement = .hidden` | tested (its own window, one for its main window, closes with it); compiled (480×720, least 380×420; closing it hides the assistant) |
| W-06 | Window "Add Emails" (owned by a main window; 1040×700, min 760×480; not restored) | WorktreeApp.swift › `addEmailWindow`, `OwnedWindow` | drawing only (see section 5 Emails) | tested (a window of its own, one for its main window; 1040×700, least 760×480 compiled) |
| W-07 | An owned window whose main window is gone closes itself at once | WorktreeApp.swift › `OwnedWindow` | `Desk.existing(owner)` | part · compiled (it looks at every tick whether its main window is still open, and closes; the test closes it by W-04's way) |
| W-08 | Settings window (⌘,) | WorktreeApp.swift › `Settings { SettingsView }` | `Desk.settings.start()` | seen (⌘, opened it) |
| W-09 | Assistant asked to open windows on nodes: the main window opens one main window per wanted node | WorktreeApp.swift › `RootView.onChange(Desk.shared.wanted)` | `Desk.takeWanted()` | tested |
| W-10 | Toolbar (detail column): section picker (see H-18), Assistant button (toggles the assistant panel) | WorktreeApp.swift › `RootView.toolbar` | `model.toggleAssistant()` | tested (the Assistant button, on the tab line, as decided: OTH-099) |
| W-11 | Toolbar: Settings button (opens Settings window) | WorktreeApp.swift › `RootView.toolbar` `SettingsLink` | drawing only | tested |
| W-12 | Toolbar "Open Elsewhere" (…) menu ▸ Open in cmux | WorktreeApp.swift › `RootView.toolbar` | `model.openInCmux(detail.folder)` | tested (the header's "Open…" menu; the cmux command is the tool's setting, never a fixed place: without it nothing starts and the message names it; with a stand-in it is started with the node's folder) |
| W-13 | Toolbar "Open Elsewhere" ▸ Claude Code | WorktreeApp.swift › `RootView.toolbar` | `model.openClaude(item)` | tested (against a stand-in cmux: a workspace asked in the node's folder, "claude" as its command) |
| W-14 | Toolbar "Open Elsewhere" ▸ Show in Finder (menu disabled during search results or with no node shown) | WorktreeApp.swift › `RootView.toolbar` | `model.showInFinder(detail.folder)` | tested (the Node menu's command; the header's menu sends the same); the menu is not disabled during search results |
| W-15 | Toolbar search field "Search the tree": Return runs the search | WorktreeApp.swift › `RootView.toolbar` | `model.runSearch()` | tested (the field in the Project Explorer, as decided: OTH-099) |
| W-16 | Search field clear button (x); emptying the text drops the results | WorktreeApp.swift › `RootView.toolbar`, `.onChange(searchText)` | `model.searchText = ""`, `model.hits = nil` | tested ("Clear" beside the count; emptying the field drops what was found) |
| W-17 | View ▸ Show / Hide Project Explorer (replaces system item) | WorktreeApp.swift › `WorktreeCommands` | hot key `.toggleSidebar`; AppKit `toggleSidebar` | seen, tested (⌘B puts the Project Explorer away and brings it back; kept in the preferences) · 2026-12-14 (REQ-234): also a button on the Project Explorer's line (the chevron the lists have), only while a node is shown, and put away a 22-pt strip with the button that brings it back; the button, the hot key and the menu do the same thing (`Shell::toggle_explorer`) |
| W-18 | View ▸ Search the Tree (puts the cursor in the search field) | WorktreeApp.swift › `WorktreeCommands` | hot key `.search`; `model.searchFocusRequests += 1` | tested (the hot key) |
| W-19 | File ▸ New Window | WorktreeApp.swift › `WorktreeCommands` | hot key `.newWindow`; `Desk.nextWindow()` | tested (the menu's command opens a window) |
| W-20 | File ▸ Open “<node>” in a New Window | WorktreeApp.swift › `WorktreeCommands` | hot key `.openInNewWindow`; `Desk.window(on:)` | tested (the title names the node; disabled with none chosen) |
| W-21 | File ▸ New Node… (inside the selected node) | WorktreeApp.swift › `WorktreeCommands` | hot key `.newNode`; `model.sheet = .newNode(parent:)` | seen (⌘N opened the sheet), tested (the key; the sheet "New node inside “X”") |
| W-22 | File ▸ New Project Collection… | WorktreeApp.swift › `WorktreeCommands` | hot key `.newTopNode`; `model.sheet = .newNode(parent: nil)` | tested |
| W-23 | File ▸ Open Tree Folder… | WorktreeApp.swift › `WorktreeCommands` | hot key `.openTree`; `model.chooseRoot()` | tested (the menu's command: the panel, a synced folder asked about) |
| W-24 | File ▸ Add Project Collections From Disk… | WorktreeApp.swift › `WorktreeCommands` | hot key `.addTopFolders`; `model.chooseTopFolders()` | tested (the menu's command: the panel; what follows: added, the sheet, S-11) |
| W-25 | File ▸ Add Folders Inside “<node>”… | WorktreeApp.swift › `WorktreeCommands` | hot key `.addFoldersInside`; `model.addFolders(inside:)` | tested (the hot key opens the sheet of the node's folders) |
| W-26 | File ▸ Add Existing Folders… | WorktreeApp.swift › `WorktreeCommands` | hot key `.addExistingFolders`; `model.sheet = .adopt` | seen, tested (the hot key) |
| W-27 | View ▸ Show Hidden Items (toggle, for the whole app) | WorktreeApp.swift › `WorktreeCommands` | hot key `.showHidden`; `Desk.showHidden` | tested (checked in the View menu) |
| W-28 | View ▸ Refresh | WorktreeApp.swift › `WorktreeCommands` | hot key `.refresh`; `model.refresh()` | tested |
| W-29 | View ▸ Update “<node>” From Its Folders (or the tree) | WorktreeApp.swift › `WorktreeCommands` | hot key `.updateFromFolders`; `model.updateFromDisk(_:)` | tested (the title names the node, or the tree; the hot key for a node and for the whole tree) |
| W-30a | View ▸ Notes (section; disabled with no node or during search results) | WorktreeApp.swift › `WorktreeCommands` `ForEach(DetailTab.allCases)` | hot key `.notes`; `model.tab = .notes` | tested |
| W-30b | View ▸ Files (section; disabled with no node or during search results) | WorktreeApp.swift › `WorktreeCommands` `ForEach(DetailTab.allCases)` | hot key `.files`; `model.tab = .files` | tested |
| W-30c | View ▸ Documents (section; disabled with no node or during search results) | WorktreeApp.swift › `WorktreeCommands` `ForEach(DetailTab.allCases)` | hot key `.documents`; `model.tab = .documents` | tested |
| W-30d | View ▸ Meetings (section; disabled with no node or during search results) | WorktreeApp.swift › `WorktreeCommands` `ForEach(DetailTab.allCases)` | hot key `.meetings`; `model.tab = .meetings` | tested |
| W-30e | View ▸ Emails (section; disabled with no node or during search results) | WorktreeApp.swift › `WorktreeCommands` `ForEach(DetailTab.allCases)` | hot key `.emails`; `model.tab = .emails` | tested |
| W-30f | View ▸ Attachments (section; disabled with no node or during search results) | WorktreeApp.swift › `WorktreeCommands` `ForEach(DetailTab.allCases)` | hot key `.attachments`; `model.tab = .attachments` | tested |
| W-30g | View ▸ References (section; disabled with no node or during search results) | WorktreeApp.swift › `WorktreeCommands` `ForEach(DetailTab.allCases)` | hot key `.references`; `model.tab = .references` | tested |
| W-30h | View ▸ Workstreams (section; disabled with no node or during search results) | WorktreeApp.swift › `WorktreeCommands` `ForEach(DetailTab.allCases)` | hot key `.workstreams`; `model.tab = .workstreams` | tested |
| W-30i | View ▸ Project Narrative (section; disabled with no node or during search results) | WorktreeApp.swift › `WorktreeCommands` `ForEach(DetailTab.allCases)` | hot key `.story`; `model.tab = .story` | tested |
| W-31 | View ▸ Include Nodes Inside (toggle) | WorktreeApp.swift › `WorktreeCommands` | hot key `.includeSubnodes`; `model.includeSubnodes` | tested (by its hot key; the menu item compiled) |
| W-32 | Node ▸ Previous Node | WorktreeApp.swift › `WorktreeCommands` | hot key `.previousNode`; `model.selectNode(by: -1)` | tested |
| W-33 | Node ▸ Next Node | WorktreeApp.swift › `WorktreeCommands` | hot key `.nextNode`; `model.selectNode(by: 1)` | tested |
| W-34 | Node ▸ Rename… | WorktreeApp.swift › `WorktreeCommands` | hot key `.rename`; `model.sheet = .rename` | tested (the hot key; disabled, and its key refused, with no node chosen) |
| W-35 | Node ▸ Move… (disabled for a project collection outside the root) | WorktreeApp.swift › `WorktreeCommands` | hot key `.moveNode`; `model.sheet = .move` | tested (the sheet; disabled for a collection outside the tree: in the view logic's test) |
| W-36 | Node ▸ Move Up | WorktreeApp.swift › `WorktreeCommands` | hot key `.moveUp`; `model.move(item, by: -1)` (enabled by `canMove`) | tested (off for the first of its folder) |
| W-37 | Node ▸ Move Down | WorktreeApp.swift › `WorktreeCommands` | hot key `.moveDown`; `model.move(item, by: 1)` | tested |
| W-38 | Node ▸ Move to History / Move Back From History | WorktreeApp.swift › `WorktreeCommands` | hot key `.toHistory`; `model.archive(item, _)` | tested (the title follows the node) |
| W-39 | Node ▸ Hide / Show Again | WorktreeApp.swift › `WorktreeCommands` | hot key `.hideNode`; `model.hide(item, _)` | tested (the title follows the node) |
| W-40 | Node ▸ Move to Trash… (asks; while the cursor is in a text view and the key is ⌘⌫, deletes to line start instead) | WorktreeApp.swift › `WorktreeCommands` | hot key `.moveToTrash`; `model.pendingRemoval = item` | tested (the hot key asks; in a text field ⌘⌫ is the field's) |
| W-41 | Node ▸ Show in Finder | WorktreeApp.swift › `WorktreeCommands` | hot key `.showInFinder`; `model.showInFinder(model.folder(of:))` | tested (what would open, written down) |
| W-42 | Node ▸ Open in cmux | WorktreeApp.swift › `WorktreeCommands` | hot key `.openInCmux`; `model.openInCmux` | tested (the node's menu and the "Open…" menu; the hot key compiled) |
| W-43 | Node ▸ Open Claude Code Here | WorktreeApp.swift › `WorktreeCommands` | hot key `.openClaude`; `model.openClaude(item)` | tested (against a stand-in cmux; with nothing set the tool names the missing setting) |
| W-44 | Node ▸ Add Emails… (opens the Add Emails window for the node) | WorktreeApp.swift › `WorktreeCommands` | hot key `.addEmails`; `model.emailTarget = item` | tested (asked again for another node, the same window turns to that node) |
| W-45 | Node ▸ Link Meeting… | WorktreeApp.swift › `WorktreeCommands` | hot key `.linkMeeting`; `model.sheet = .linkMeeting` | tested (the operation, as the menu sends it; it has no key) |
| W-46 | Node ▸ Add Reference… | WorktreeApp.swift › `WorktreeCommands` | hot key `.addReference`; `model.sheet = .addReference` | tested |
| W-47 | Node ▸ Project Settings… / Project Collection Settings… (title by whether the node is a root) | WorktreeApp.swift › `WorktreeCommands` | hot key `.projectSettings`; `model.sheet = .projectSettings` | seen, tested (the hot key; the title is "Project Collection Settings…" for a collection, in the view logic's test) |
| W-48 | Assistant ▸ Show Assistant / Hide Assistant | WorktreeApp.swift › `WorktreeCommands` | hot key `.toggleAssistant`; `model.toggleAssistant()` | tested |
| W-49 | Assistant ▸ Open the Assistant in Its Own Window / Put the Assistant Back in the Main Window | WorktreeApp.swift › `WorktreeCommands` | hot key `.assistantWindow`; `model.assistantPlacement = .window/.panel` | tested |
| W-50 | Assistant ▸ New Conversation (only when ready and not running) | WorktreeApp.swift › `WorktreeCommands` | hot key `.newConversation`; `assistant.newConversation()` | tested |
| W-51 | Assistant ▸ Stop the Answer | WorktreeApp.swift › `WorktreeCommands` | hot key `.stopAnswer`; `assistant.stopAnswer()` | tested |
| W-52 | Assistant ▸ Tasks in Progress (toggle the tasks popover) | WorktreeApp.swift › `WorktreeCommands` | hot key `.assistantTasks`; `model.showAssistantTasks.toggle()` | tested |
| W-53 | Assistant ▸ Earlier Conversations (toggle the history popover) | WorktreeApp.swift › `WorktreeCommands` | hot key `.assistantHistory`; `model.showAssistantHistory.toggle()` | tested |
| W-54 | Assistant ▸ Activity / Conversation (switches the assistant's tab) | WorktreeApp.swift › `WorktreeCommands` | hot key `.assistantActivity`; `UserDefaults "assistant.tab"` | tested |
| W-55 | Menus act on the front window's model, also when the front window is its assistant or Add Emails window; items disabled when no tree is ready (`configError`, `needsInit`, `needsRoot`) | WorktreeApp.swift › `WorktreeCommands.unready`, `OwnedWindow.focusedSceneValue` | drawing only | tested (a command asked in the Add Emails window is done by its main window; items disabled when no tree is ready, in the view logic's test of the menus) |
| W-56 | Edit ▸ Paste on the Files and Documents lists (system item, no own hot key) | FilesTab.swift / NodeDetailView.swift › `onPasteCommand` | `model.paste(intoFilesOf:)` / `model.paste(intoDocumentsOf:folder:)` | tested (Edit ▸ Paste and ⌘V: the lists' own paste, in Files and in Documents) |
| W-57 | Edit ▸ Copy on the Files list copies the full paths | FilesTab.swift › `onCopyCommand` | drawing only (pasteboard) | tested (Edit ▸ Copy and ⌘C: the full paths of the chosen) |

## 2 Project Explorer

| # | Screen or action | Swift source | Model call | GPUI app |
|---|---|---|---|---|
| PE-01 | List of visible rows (nodes, indented by depth; selection = `model.selection`); width 240–460, ideal 300 | SidebarView.swift › `SidebarView` | `model.visibleRows`, `model.selection` | tested (rows by depth; its edge dragged, 240 … 460, ideal 300, kept) |
| PE-02 | Node row: chevron to open/close the node (only with children) | SidebarView.swift › `NodeRow` | `model.collapsed` insert/remove | seen |
| PE-03 | Node row: kind icon, title, hidden mark (eye.slash, row dimmed), git mark (own repository orange / inside one dimmed), external-folder mark | SidebarView.swift › `NodeRow` | drawing only | part · seen (an icon by kind, title; hidden and History dimmed); no git or external marks |
| PE-04 | Node row: assistant task mark (task in progress in this node, with its health) | SidebarView.swift › `NodeRow`, TasksView.swift › `TaskMark` | `assistant.task(inNode:)`, `assistant.health(of:)` | tested (working, waiting for approval; quiet compiled) |
| PE-05 | Node row: status capsule; count badge (documents+meetings+emails); on a closed node, the count of what nodes under it hold | SidebarView.swift › `NodeRow`, `CountBadge` | drawing only | part · seen (the counts with their icons); no status capsule |
| PE-06 | History row under a node ("History n"): click opens/closes the archived nodes; not selectable | SidebarView.swift › `HistoryRow` | `model.historyOpen` | seen |
| PE-07 | Drag a node among its siblings to reorder (insertion line) | SidebarView.swift › `.onMove` | `model.moveRow(from:to:)` | tested (dragged onto a node beside it; a line above the row it is dropped on) |
| PE-08 | Drop folders from the Finder on the list: they are offered as project collections | SidebarView.swift › `.dropDestination(for: URL)` | `model.offerTopFolders(_:)` | compiled (dropped folders are offered as project collections; a drop cannot be made without a screen) |
| PE-09 | Key Return: rename the selected node | SidebarView.swift › `.onKeyPress(.return)` | `model.sheet = .rename` | tested |
| PE-10 | Key ←: closes an open node; on a closed node or a leaf selects its parent | SidebarView.swift › `.onKeyPress(.leftArrow)` | `model.arrow(left: true)` | tested |
| PE-11 | Key →: opens a closed node that has children (does not move the selection) | SidebarView.swift › `.onKeyPress(.rightArrow)` | `model.arrow(left: false)` | tested |
| PE-12 | Context ▸ New Node Inside… | SidebarView.swift › `contextMenu` | `model.sheet = .newNode(parent: item)` | seen (the menu), tested (the sheet) |
| PE-13 | Context ▸ Add Folders From Inside… | SidebarView.swift › `contextMenu` | `model.addFolders(inside:)` | tested |
| PE-14 | Context ▸ Rename… | SidebarView.swift › `contextMenu` | `model.sheet = .rename` | seen, tested |
| PE-15 | Context ▸ Move… (not for external collections) | SidebarView.swift › `contextMenu` | `model.sheet = .move` | tested |
| PE-16 | Context ▸ Move Up | SidebarView.swift › `contextMenu` | `model.move(item, by: -1)` | tested |
| PE-17 | Context ▸ Move Down | SidebarView.swift › `contextMenu` | `model.move(item, by: 1)` | tested |
| PE-18 | Context ▸ Open in New Window | SidebarView.swift › `contextMenu` | `Desk.window(on:)` | tested |
| PE-19 | Context ▸ Show in Finder | SidebarView.swift › `contextMenu` | `model.showInFinder` | tested (what would open, written down by the test) |
| PE-20 | Context ▸ Open in cmux | SidebarView.swift › `contextMenu` | `model.openInCmux` | tested (see W-12) |
| PE-21 | Context ▸ Open Claude Code Here | SidebarView.swift › `contextMenu` | `model.openClaude(item)` | tested (the same act as W-43, from the node's menu) |
| PE-22 | Context ▸ Update From Its Folders | SidebarView.swift › `contextMenu` | `model.updateFromDisk(item)` | tested (the sheet of what was found; Escape) |
| PE-23 | Context ▸ Project Settings… / Project Collection Settings… | SidebarView.swift › `contextMenu` | `model.sheet = .projectSettings` | tested (the row's menu names it by the node; the act by the hot key) |
| PE-24 | Context ▸ Move to History / Move Back From History | SidebarView.swift › `contextMenu` | `model.archive(item, _)` | tested |
| PE-25 | Context ▸ Hide / Show Again | SidebarView.swift › `contextMenu` | `model.hide(item, _)` | tested |
| PE-26 | Context ▸ Remove From the Tree (the Folder Stays) — external collections only | SidebarView.swift › `contextMenu` | `model.removeTopFolder(item)` | tested |
| PE-27 | Context ▸ Move to Trash… (others; asks, see D-01) | SidebarView.swift › `contextMenu` | `model.pendingRemoval = item` | seen (the menu), tested |
| PE-28 | Empty tree overlay: "Add Project Collections From Disk…" | SidebarView.swift › overlay | `model.chooseTopFolders()` | tested (the same panel as S-05) |
| PE-29 | Empty tree overlay: "Add Folders of <root>…" | SidebarView.swift › overlay | `model.sheet = .adopt` | tested |
| PE-30 | Empty tree overlay: "New Node…" | SidebarView.swift › overlay | `model.sheet = .newNode(parent: nil)` | tested |
| PE-31 | Explorer toolbar "+" menu ▸ Inside the Selected Node… | SidebarView.swift › toolbar | `model.sheet = .newNode(parent: selectedItem)` | tested (the button "New…", and the "＋" menu's item, which asks for the same operation as the hot key) |
| PE-32 | "+" ▸ As a Project Collection… | SidebarView.swift › toolbar | `model.sheet = .newNode(parent: nil)` | seen (the "＋" menu), tested (its item asks for the operation the hot key does) |
| PE-33 | "+" ▸ Project Collections From Folders on Disk… | SidebarView.swift › toolbar | `model.chooseTopFolders()` | tested (the same panel as W-24) |
| PE-34 | "+" ▸ From the Folders Inside the Selected Node… | SidebarView.swift › toolbar | `model.addFolders(inside:)` | tested (the "＋" menu's item asks for the operation of PE-13) |
| PE-35 | "+" ▸ From Existing Folders… | SidebarView.swift › toolbar | `model.sheet = .adopt` | seen (the "＋" menu), tested (its item asks for the operation the hot key does) |
| PE-36 | "+" ▸ Update the Selected Node From Its Folders | SidebarView.swift › toolbar | `model.updateFromDisk(selectedItem)` | seen (the "＋" menu), tested (its item asks for the operation the hot key does) |
| PE-37 | "+" ▸ Update the Whole Tree From Its Folders | SidebarView.swift › toolbar | `model.updateFromDisk(nil)` | seen (the "＋" menu), tested |
| PE-38 | "+" ▸ Show Hidden (toggle) | SidebarView.swift › toolbar | `model.showHidden` | tested (a button, and a ticked item of the "＋" menu) |
| PE-39 | Explorer toolbar Refresh button (a spinner instead while `working > 0`) | SidebarView.swift › toolbar | `model.refresh()` | part · tested (the button reads the tree again); compiled (its spinner and "Working…" meanwhile) |
| PE-42 | No node selected: "Select a node" placeholder | WorktreeApp.swift › `RootView` | drawing only | seen |

## 3 Start screens

| # | Screen or action | Swift source | Model call | GPUI app |
|---|---|---|---|---|
| S-01 | "Worktree is not configured" screen with the problem text | WorktreeApp.swift › `RootView` (`configError`) | drawing only | part · tested (in the window's logic: a setting the tool cannot work without, other than the tree's folder, is said apart); compiled (the screen) |
| S-02 | …"Open Settings…" | WorktreeApp.swift › `RootView` | drawing only (`SettingsLink`) | compiled |
| S-03 | …"Try Again" | WorktreeApp.swift › `RootView` | `model.start()` | part · tested (in the window's logic: trying again takes the screen away); compiled (the button) |
| S-04 | "Choose the folder of your tree" screen (`needsRoot`) ▸ "Choose Folder…" | WorktreeApp.swift › `RootView` | `model.chooseRoot()` | tested (the screen; "Choose Folder…" gives the system's panel, its folder used) |
| S-05 | "This folder is not a tree yet" screen (`needsInit`) ▸ "Add Project Collections From Disk…" | WorktreeApp.swift › `RootView` | `model.chooseTopFolders()` | tested (the panel of several folders; they become project collections, then the sheet of their folders) |
| S-06 | … ▸ "Choose From Its Folders…" | WorktreeApp.swift › `RootView` | `model.sheet = .adopt` | tested |
| S-07 | … ▸ "Start Empty" | WorktreeApp.swift › `RootView` | `model.createRoot()` | tested |
| S-08 | … ▸ "Another Folder…" | WorktreeApp.swift › `RootView` | `model.chooseRoot()` | compiled |
| S-09 | Alert "This folder is synced by <service>" (chosen root is in a synced folder): "Use It Anyway" (Return) | WorktreeApp.swift › `RootView.alert(pendingRoot)` | `model.useRoot(path)` | tested ("Use It Anyway" with Return: the synced folder is used) |
| S-10 | … "Cancel" (no Escape shortcut set explicitly; role cancel) | WorktreeApp.swift › `RootView.alert(pendingRoot)` | `model.pendingRoot = nil` | tested (Escape: the tree's folder stays) |
| S-11 | Alert "Some of these folders are synced" (project collections being added): "Add Them Anyway" (Return) | WorktreeApp.swift › `RootView.alert(pendingTop)` | `model.addTopFolders(paths)` | tested (the question; Return adds) |
| S-12 | … "Cancel" (role cancel) | WorktreeApp.swift › `RootView.alert(pendingTop)` | `model.pendingTop = nil` | tested (Escape adds nothing) |
| S-13 | Adopt sheet "Which folders are in the tree" / "Which folders inside “<node>” are in the tree": shows the folder path; reads 3 levels on open | AdoptSheet.swift › `AdoptSheet`, `ScanModel.load` | `model.scan(dir, depth: 3)` | seen, tested (both titles, the folder's path, three levels read away from the window's thread) |
| S-14 | Adopt: "Add Project Collections From Disk…" (whole-tree scope only; closes the sheet then opens the panel after 0.5 s) | AdoptSheet.swift › `AdoptSheet` | `model.chooseTopFolders()` | part · seen (the button), tested (there for the whole tree only); compiled (it closes the sheet and opens the panel) |
| S-15a | Adopt: menu "Mark All at the Top" / "Mark All Directly Inside" ▸ As Folders | AdoptSheet.swift › `AdoptSheet` | `ScanModel.mark(childrenOf: nil, as: .folder)` | tested (as buttons of the sheet's bar, not a menu) |
| S-15b | Adopt: menu "Mark All at the Top" / "Mark All Directly Inside" ▸ As Projects | AdoptSheet.swift › `AdoptSheet` | `ScanModel.mark(childrenOf: nil, as: .project)` | tested (as buttons of the sheet's bar, not a menu) |
| S-15c | Adopt: menu "Mark All at the Top" / "Mark All Directly Inside" ▸ As Topics | AdoptSheet.swift › `AdoptSheet` | `ScanModel.mark(childrenOf: nil, as: .topic)` | tested (as buttons of the sheet's bar, not a menu) |
| S-16 | Adopt: that menu ▸ Clear Everything | AdoptSheet.swift › `AdoptSheet` | drawing only (`scan.chosen`, `scan.released` cleared) | tested (a button of the sheet's bar, not a menu) |
| S-17 | Adopt row: chevron to open a folder (reads deeper levels when not read yet; spinner while reading) | AdoptSheet.swift › `ScanRowView`, `ScanModel.toggle/loadChildren` | `model.scan(dir, depth: 3)` | seen, tested (opens and closes; deeper levels read when opened); compiled ("…" while reading) |
| S-18 | Adopt row: checkbox — tick a folder to make it a node (default kind Project); untick a node to release it (takes nodes under it); disabled when unreadable | AdoptSheet.swift › `ScanRowView`, `ScanModel.set` | drawing only | seen, tested (tick, untick a node; a folder that cannot be read: in the logic's tests) |
| S-19a | Adopt row: kind button "Folder" for a ticked folder | AdoptSheet.swift › `ScanRowView` | drawing only (`scan.chosen[path] = .folder`) | compiled |
| S-19b | Adopt row: kind button "Project" for a ticked folder | AdoptSheet.swift › `ScanRowView` | drawing only (`scan.chosen[path] = .project`) | seen |
| S-19c | Adopt row: kind button "Topic" for a ticked folder | AdoptSheet.swift › `ScanRowView` | drawing only (`scan.chosen[path] = .topic`) | tested |
| S-20 | Adopt row texts: "In the tree · kind", "Leaves the tree · the folder stays", "Cannot be read", "Becomes a folder of the tree", counts of folders/files | AdoptSheet.swift › `ScanRowView` | drawing only | part · seen, tested ("In the tree · kind", "Leaves the tree", "Becomes a folder of the tree", folders); "Cannot be read" in the logic's tests |
| S-21a | Adopt row context menu ▸ Mark Its Subfolders as Folders | AdoptSheet.swift › `AdoptSheet` contextMenu | `ScanModel.mark(childrenOf: path, as: .folder)` | seen (the menu item) |
| S-21b | Adopt row context menu ▸ Mark Its Subfolders as Projects | AdoptSheet.swift › `AdoptSheet` contextMenu | `ScanModel.mark(childrenOf: path, as: .project)` | seen (the menu item) |
| S-21c | Adopt row context menu ▸ Mark Its Subfolders as Topics | AdoptSheet.swift › `AdoptSheet` contextMenu | `ScanModel.mark(childrenOf: path, as: .topic)` | seen (chosen from the menu by hand: the subfolders ticked as topics), tested |
| S-22 | Adopt row context menu ▸ Clear Its Subfolders | AdoptSheet.swift › `AdoptSheet` contextMenu | `ScanModel.mark(childrenOf: path, as: nil)` | seen (the menu item), tested (its action) |
| S-23 | Adopt summary line (or "Problem: …" in red) | AdoptSheet.swift › `AdoptSheet.summary` | drawing only | seen, tested (the summary); compiled ("Problem: …") |
| S-24 | Adopt: "Add to Tree" / "Apply" (Return) | AdoptSheet.swift › `SheetFrame` | `model.applyFolders(add:release:)` | seen, tested ("Add to Tree" and "Apply", Return and the button; nothing decided does nothing) |
| S-25 | Adopt: "Cancel" (Escape) | Sheets.swift › `SheetFrame` | drawing only | tested (Escape changes nothing) |
| S-26 | Updated sheet "“<node>” was compared with its folders" / "The tree was compared…": "Nothing changed" or sections Back in the tree / Now folders of the tree / Titles that follow a renamed folder / New folders that are not nodes | Sheets.swift › `UpdatedSheet` | drawing only | seen (a new folder), tested (both titles, "Nothing changed", new folders); compiled (the other three sections) |
| S-27 | Updated sheet: "Choose Among Its Folders…" (closes, then opens the adopt sheet scoped to the node after 0.45 s) | Sheets.swift › `UpdatedSheet` | `model.sheet = .adoptUnder(scope)` / `.adopt` | seen (the button), tested (opens the folders of the node) |
| S-28 | Updated sheet: "Done" (Return) | Sheets.swift › `UpdatedSheet` | drawing only | seen, tested (Return) |

## 4 Node header and tab bar

| # | Screen or action | Swift source | Model call | GPUI app |
|---|---|---|---|---|
| H-01 | Full header: kind icon, title, path (selectable, truncated with tooltip) | NodeDetailView.swift › `NodeDetailView.titleBlock` | drawing only | part · seen (title, kind, status, tags, path as text) |
| H-02a | Kind picker ▸ Folder | NodeDetailView.swift › `properties` | `model.set(["--kind", "folder"])` | tested (Folder set by its button) |
| H-02b | Kind picker ▸ Project | NodeDetailView.swift › `properties` | `model.set(["--kind", "project"])` | tested (Project set by its button) |
| H-02c | Kind picker ▸ Topic | NodeDetailView.swift › `properties` | `model.set(["--kind", "topic"])` | tested (three buttons, not a picker) |
| H-03 | Status field: Return saves; empty removes | NodeDetailView.swift › `properties` | `model.set(["--status", …])` | tested |
| H-04 | Tag capsule (x) removes a tag | NodeDetailView.swift › `properties` | `model.set(["--untag", tag])` | tested |
| H-05 | "Add tag" field: Return adds the tag | NodeDetailView.swift › `properties` | `model.set(["--tag", tag])` | tested |
| H-06 | Fold button (chevron): makes the header one line / full again (remembered for all nodes) | NodeDetailView.swift › `headerFold` | drawing only (`ViewMemory detail.header.compact`) | seen, tested (kept for all nodes and for the next start) |
| H-07 | Compact header: icon, title, path, status capsule, first 3 tags and "+n", mail menu | NodeDetailView.swift › `header` (compact) | drawing only | seen, tested (kind as a word, title, path, status, the first 3 tags and "+n", the mail menu) |
| H-08 | Progress text while emails are moved/collected ("gathering") | NodeDetailView.swift › `mailPart` | drawing only (`model.gathering`) | compiled (the text beside the mail menu and in the two sheets) |
| H-09 | Mail menu title: "<folder> · updated <date>" or "Mail never updated" | NodeDetailView.swift › `mailMenuTitle` | drawing only | seen, tested |
| H-10 | Mail menu ▸ (mailbox folder row: name and "in <parent>") — opens the folder chooser | NodeDetailView.swift › `mailPart` | `editingMailbox = true` → `MailboxFolderSheet` | seen, tested (the menu's first row: the name and "in <parent>") |
| H-11 | Mail menu ▸ Show in M365Mail | NodeDetailView.swift › `mailPart` | `model.openMailboxFolder()` | tested (a button of the header; the stand-in was asked to open the folder) |
| H-12 | Mail menu ▸ Move the Node’s Emails Here… (gather plan; sheet, or a note when nothing to move) | NodeDetailView.swift › `mailPart` | `model.gatherPlan()` | tested |
| H-13 | Mail menu ▸ Save the Folder’s New Emails… (collect plan; sheet or note) | NodeDetailView.swift › `mailPart` | `model.collectMail(confirm: false)` | tested |
| H-14 | Mail menu ▸ Change Folder… | NodeDetailView.swift › `mailPart` | `editingMailbox = true` | tested |
| H-15 | Mail menu ▸ Choose Mailbox Folder… (no folder set) | NodeDetailView.swift › `mailPart` | `editingMailbox = true` | tested |
| H-16 | Mail menu ▸ Mark Mail Updated Now (shows last date) | NodeDetailView.swift › `mailPart` | `model.markMailChecked()` | tested (the item shows the last date; the menu's title too) |
| H-17 | Row "Include nodes inside" toggle under the header (for Documents, Meetings, Emails, Attachments when the node has children) | NodeDetailView.swift › `NodeDetailView.body` | `model.includeSubnodes` | seen (the line), tested (a line of its own under the tabs) |
| H-18 | Section picker in the title bar: one icon button per section with its count; selected one tinted | NodeDetailView.swift › `SectionPicker` | `model.tab = tab` | part · seen (names with counts, under the header) |
| H-19 | Counts: Files = files; Documents = not archived; Meetings/Emails/Attachments include files marked so; Emails respect Show Hidden; References = out+in | NodeDetailView.swift › `SectionPicker.count` | drawing only | part · seen (plain counts of what is listed) |
| H-20 | "Files of the case marked as <role>s (n)" strip under Meetings, Emails, Attachments: per file "Open" | FilesTab.swift › `MarkedFiles` | `model.openFile(file)` | tested (the list; "Open" compiled) |
| H-21 | … per file "Show in Files" | FilesTab.swift › `MarkedFiles` | `model.tab = .files` | tested |
| H-22 | SlimBar of every tab: buttons with names when they fit, icons alone otherwise; ⓘ shows the tab's sentence | Hint.swift › `SlimBar` | drawing only | part · seen (icons and names; the buttons wrap to a second line); no ⓘ |
| H-23 | SlimBar buttons — Documents: New, Sort, Send by Email…, Folder | NodeDetailView.swift › `DocumentsTab.listBar` | see section 5 | seen, tested (three New buttons, New Folder…, Sort, Send by Email…, Folder) |
| H-24 | SlimBar buttons — Files: View (Tree/List), filter menu, n selected, Mark As, New Folder…, Expand All, Collapse All, Paste, Refresh, Folder | FilesTab.swift › `FilesTab` | see section 5 | tested (see F rows) |
| H-25 | SlimBar buttons — Emails: New Folder, Expand All, Collapse All, order, Hidden menu, Clean Disclaimers…, Add Email… | EmailsTab.swift › `EmailsTab` | see section 5 | tested (see E rows) |
| H-26 | SlimBar buttons — Attachments: Review Old Versions (n)…, New Folder | NodeDetailView.swift › `AttachmentsTab` | see section 5 | seen, tested (Review Old Versions (n)…, New Folder…) |
| H-27 | SlimBar buttons — Meetings: Newest/Oldest First, Refresh, Link Meeting… | NodeDetailView.swift › `MeetingsTab` | see section 5 | seen, tested (Link Meeting…, Newest / Oldest First); compiled (Refresh, with a spinner while reading) |
| H-28 | SlimBar buttons — References: Add Reference… | NodeDetailView.swift › `ReferencesTab` | see section 5 | tested |
| H-29 | Workstreams and Project Narrative have their own top line (not SlimBar): status text, Ask the Assistant…, (Export…), Update | NodeDetailView.swift › `WorkstreamsTab`; StoryTab.swift › `StoryTab` | see section 5 | tested (status text, Ask the Assistant…, Export… on the narrative, Update) |

## 5 Tabs

### 5.1 Notes

| # | Screen or action | Swift source | Model call | GPUI app |
|---|---|---|---|---|
| N-01 | Notes list: dated entries parsed from notes.md (`## <date>` heading + Markdown text); "No notes yet" when empty | NodeDetailView.swift › `NotesTab`, `NoteEntry.parse`; RichText.swift › `MarkdownView` | drawing only (`model.notes`) | seen, tested (dated entries from notes.md, each drawn as Markdown; "No notes yet" compiled) |
| N-02 | Note editor (multi-line text box, 72 pt high) | NodeDetailView.swift › `NotesTab` | drawing only | tested (several lines; ⌘Return adds) |
| N-03 | "Add Note" (disabled when empty; clears the box on success) | NodeDetailView.swift › `NotesTab` | hot key `.addNote`; `model.addNote(text)` | seen (the button), tested (its hot key ⌘Return adds and empties the field; nothing when empty) |

### 5.2 Documents

| # | Screen or action | Swift source | Model call | GPUI app |
|---|---|---|---|---|
| DO-01 | Split: list left (ideal 280, min 200, collapsible) / document right (min 320) | NodeDetailView.swift › `DocumentsTab.body` (`SplitPanes "split.documents"`) | drawing only | tested (the list beside the document, its edge dragged: ideal 280, at least 200 and 320; closed and opened; kept apart from the other tabs) · 2026-12-14 (BUG-072): the fold is upstream's chevron at the top of the divider, there with or without an item shown, and a 22-pt strip with it while the list is closed (`Shell::beside_list`); until then it was a "Hide List" word in the viewer's header only, missing with nothing shown and gone for good once the list was closed and the viewer closed |
| DO-02 | Empty state "No documents" (no documents and no folders) | NodeDetailView.swift › `DocumentsTab.body` | drawing only | tested |
| DO-03 | New ▸ Word Document… (asks a name; creates, selects and opens it) | NodeDetailView.swift › `listBar`, `create()` | `model.newDocument(in:name:)`, `model.openFile` | tested (New ▸ Word Document…, the name asked; made, chosen among the documents and opened in its program) |
| DO-04 | New ▸ Excel Workbook… | NodeDetailView.swift › `listBar`, `create()` | `model.newDocument(in:name:)` | tested |
| DO-05 | New ▸ PowerPoint Presentation… | NodeDetailView.swift › `listBar`, `create()` | `model.newDocument(in:name:)` | tested |
| DO-06 | New ▸ Folder… (top level) | NodeDetailView.swift › `listBar` | `model.addDocumentFolder(in:path:)` | tested |
| DO-07 | New ▸ Paste from Clipboard (into the folder of the selected own document, else top) | NodeDetailView.swift › `pasteDocuments()` | `model.paste(intoDocumentsOf:folder:)` | tested (text, at the top); compiled (into the folder of the chosen document) |
| DO-08 | Edit ▸ Paste while the list is in use (files, PNG/TIFF/image, text) | NodeDetailView.swift › `.onPasteCommand` | `model.paste(intoDocumentsOf:folder:)` | tested (text from the clipboard; pictures and files compiled) |
| DO-09 | Sort menu ▸ Name (A to Z / Z to A; same item again reverses) | NodeDetailView.swift › `sort(by:)` | drawing only (memory `view.documents.sort`) | tested (the same item again turns it round; kept in the preferences) |
| DO-10 | Sort menu ▸ Date and Time (Newest / Oldest First) | NodeDetailView.swift › `sort(by:)` | drawing only | tested (newest first, then oldest first by the same item again) |
| DO-11 | "Send by Email…" (bar; the selected documents pre-ticked) | NodeDetailView.swift › `listBar` | `model.sheet = .mailDocuments(chosen:)` | tested (the button; the chosen documents ticked to begin with) |
| DO-12 | "Folder" (bar): shows the node's folder in the Finder | NodeDetailView.swift › `listBar` | `model.openFile(detail.folder)` | tested |
| DO-13 | Folder row: chevron + name + count; click opens/closes (remembered per node) | NodeDetailView.swift › `folderRow`, `toggle` | drawing only (memory `view.documents.closed.<node>`) | tested (name, count, open or closed by a click); compiled (kept per node in the preferences) |
| DO-14 | Drop documents (dragged rows) on a folder row: moves them into it | NodeDetailView.swift › `folderRow.dropDestination` | `model.moveDocuments(_:to:)` | tested |
| DO-15 | Folder context ▸ New Folder Inside… | NodeDetailView.swift › `folderRow.contextMenu` | `model.addDocumentFolder(in:path:)` | tested |
| DO-16 | Folder context ▸ Rename… | NodeDetailView.swift › `folderRow.contextMenu` | `model.renameDocumentFolder(_:to:)` | tested |
| DO-17 | Folder context ▸ Remove Folder… (asks, see D-18) | NodeDetailView.swift › `folderRow.contextMenu` | `model.removeDocumentFolder(_:)` | tested (asks: D-18) |
| DO-18 | Document row: origin icon (click → Files / Attachments), name, version badge "vN/M", note mark, date · size · kind · node | NodeDetailView.swift › `row`, `DocumentOrigin` | `model.showSource(of:)` (icon click) | tested (name, where it comes from as a word, "vN/M", note mark, date · size · kind · node); seen (an icon by kind) |
| DO-19 | Rows are draggable (document id) | NodeDetailView.swift › `row.draggable` | drawing only | tested |
| DO-20 | Multi-select in the list (⌘/⇧-click); one selected → shown on the right | NodeDetailView.swift › `DocumentsTab.selection` | drawing only | tested (⌘-click; ⇧-click by the same code as the files') |
| DO-21 | Row context ▸ Add Note… / Edit Note… | NodeDetailView.swift › `row.contextMenu` | `model.editNote(...)` → sheet `.note` | seen (the menu), tested |
| DO-22 | Row context ▸ Open | NodeDetailView.swift › `row.contextMenu` | `model.openFile` | tested |
| DO-23 | Row context ▸ Show in Finder | NodeDetailView.swift › `row.contextMenu` | `model.showInFinder` | tested |
| DO-24 | Row context ▸ Show in Files (file of the folder) | NodeDetailView.swift › `row.contextMenu` | `model.showSource(of:)` | tested |
| DO-25 | Row context ▸ Show Attachment (attachment) | NodeDetailView.swift › `row.contextMenu` | `model.showSource(of:)` | tested |
| DO-26 | Row context ▸ Send by Email… (this one) | NodeDetailView.swift › `row.contextMenu` | `model.sheet = .mailDocuments` | tested (the menu's action, also for a document of a node inside; the item compiled) |
| DO-27 | Row context ▸ Not a Document (attachment only) | NodeDetailView.swift › `row.contextMenu` | `model.unmarkDocument(_:)` | tested |
| DO-28 | Row context ▸ Rename… (only own `_documents` ones; extension kept) | NodeDetailView.swift › `startRename`, `rename()` | `model.rename(document, to:)` | seen (the menu and the sheet), tested |
| DO-29 | Row context ▸ Move to Folder / Move N Documents to Folder ▸ <each folder path> | NodeDetailView.swift › `moveMenu` | `model.moveDocuments(_:to: path)` | tested (one document; the folders in a submenu "Move to Folder"); compiled (several) |
| DO-30 | … ▸ No Folder | NodeDetailView.swift › `moveMenu` | `model.moveDocuments(_:to: nil)` | tested |
| DO-31 | Row context ▸ Versions ▸ Link These N as Versions, Oldest First (several of one node) | NodeDetailView.swift › `versionMenu` | `model.linkVersions(_:)` | tested |
| DO-32 | … Versions ▸ This Is the Version After ▸ <other document> | NodeDetailView.swift › `versionMenu`, `VersionChoices` | `model.linkVersions([other, document])` | tested |
| DO-33 | … Versions ▸ This Is the Version Before ▸ <other document> | NodeDetailView.swift › `versionMenu`, `VersionChoices` | `model.linkVersions([document, other])` | tested |
| DO-34 | … Versions ▸ Take Out of Its Versions / Take These Out of Their Versions | NodeDetailView.swift › `versionMenu` | `model.unlinkVersions(_:)` | tested (one); compiled (several) |
| DO-35 | Row context ▸ Move to History / Move N Documents to History | NodeDetailView.swift › `row.contextMenu` | `model.archiveDocuments(_:, true)` | tested (one row); compiled (several, with their count in the item) |
| DO-36 | Row context ▸ Move Back From History | NodeDetailView.swift › `row.contextMenu` | `model.archiveDocuments(_:, false)` | tested (one row); compiled (several) |
| DO-37 | Row context ▸ Move to Trash… / Move N Documents to Trash… (asks, see D-03) | NodeDetailView.swift › `row.contextMenu` | `model.pendingTrash = .documents` | tested (one row); compiled (several) |
| DO-38 | Delete key (⌫ / ⌘⌫) on selected rows: asks to trash | NodeDetailView.swift › `.onDeleteCommand` | `model.pendingTrash = .documents` | tested (⌫); compiled (⌘⌫) |
| DO-39 | History row (documents in History, count; closed unless opened; remembered app-wide); rows dimmed | NodeDetailView.swift › `DocumentsTab.body` | drawing only (memory `view.documents.history`) | tested (the row with its count, closed until clicked; rows dimmed; read back from the preferences after another node) |
| DO-40 | Several selected: right side "N documents selected" with names, "Move N Documents to Trash…" | NodeDetailView.swift › `DocumentsTab.body` | `model.pendingTrash = .documents` | tested (the count, the names, the button's words; the button asks) |
| DO-41 | … "Send by Email…" for the selected | NodeDetailView.swift › `DocumentsTab.body` | `model.sheet = .mailDocuments` | tested (both chosen ticked to begin with) |
| DO-42 | None selected: "Select a document" | NodeDetailView.swift › `DocumentsTab.body` | drawing only | tested |
| DO-43 | Document line: origin, name; buttons Show in Files / Show Attachment | NodeDetailView.swift › `documentLine` | `model.showSource(of:)` | tested (where it comes from, as words; "Show in Files" goes there; "Show Attachment" goes to Attachments, chosen) |
| DO-44 | Document line: Open | NodeDetailView.swift › `documentLine` | `model.openFile` | tested |
| DO-45 | Document line: Show in Finder | NodeDetailView.swift › `documentLine` | `model.showInFinder` | tested |
| DO-46 | Document line: Rename… (disabled for files of the folder and attachments) | NodeDetailView.swift › `documentLine` | `model.rename(document, to:)` | tested |
| DO-47 | Document line: Move to Trash… | NodeDetailView.swift › `documentLine` | `model.pendingTrash = .documents([document])` | tested (asks; Escape) |
| DO-48 | Document line falls back to icons only when narrow (`ViewThatFits`) | NodeDetailView.swift › `reader` | drawing only | part · compiled (icons and names; the buttons go to a second line when narrow) |
| DO-49 | Versions strip (when the document is in a line of >1): steps "vN date", the shown one tinted; click a step selects that version | NodeDetailView.swift › `versionStrip` | drawing only (`selection = [step.id]`) | tested |
| DO-50 | Versions strip: "Changes" toggle (only when there is a previous version; remembered) | NodeDetailView.swift › `versionStrip` | drawing only (memory `documents.changes`) | tested (only with a version before; kept in the preferences) |
| DO-51 | Changes panel shown under the strip; its lower edge dragged to resize (80 … room−270; resize cursor; remembered) | NodeDetailView.swift › `changesEdge` | drawing only (`view.documents.changes.height`) | tested (its edge dragged: 80 … 600, kept in the preferences; two buttons too) |
| DO-52 | Changes panel: waits 0.3 s, then loads the comparison (again when either file changes) | VersionChangesView.swift › `VersionChangesPanel.task(id: key)` | `model.versionChanges(of:)` | tested (asked 0.3 s after the version is shown, only if it is still the one in view; again for another version) |
| DO-53 | Changes panel: "Since vN · name", counts changed/new/removed/unchanged, "n without text" | VersionChangesView.swift › `compared` | drawing only | tested |
| DO-54 | Changes panel: Text / Pages segmented picker (paged documents only; remembered) | VersionChangesView.swift › `compared` | drawing only (memory `documents.changes.pages`) | compiled |
| DO-55 | Changes panel: ‹ previous change | VersionChangesView.swift › `compared` | drawing only (`step`) | tested |
| DO-56 | Changes panel: › next change, "i of n" | VersionChangesView.swift › `compared` | drawing only | tested ("1 of 1"); compiled (the step) |
| DO-57 | Changes panel: close (x) — turns Changes off | VersionChangesView.swift › `closeButton` | drawing only (`close()`) | tested |
| DO-58 | Changes panel: strip of part marks (coloured by changed/new/same; dashed = no text / removed); click shows that part | VersionChangesView.swift › `mark`, `choose(now:)`, `choose(old:)` | `model.versionChanges(of:pages:/removed:pictures:)` | tested (a mark for each part with its state; a click shows the part; ⌘-click pairs); compiled (colours, dashes) |
| DO-59 | ⌘-click a mark of the other version: compare the two chosen parts as a pair | VersionChangesView.swift › `choose(now:)` / `choose(old:)` with `commandHeld` | `model.versionChanges(of:pictures:pair:)` | tested |
| DO-60 | "Compare With" menu ▸ a removed part (for a part of this version) / a new or changed part (for a removed one) | VersionChangesView.swift › `compareMenu` | `model.versionChanges(of:pair:)` | tested (the menu's item: a part against a removed one) |
| DO-61 | "Compare With" ▸ Show <Unit> N Alone (when a pair is shown) | VersionChangesView.swift › `compareMenu` | drawing only | tested |
| DO-62 | Part detail as text: removed words struck red, added words green-highlighted; "Only the start … is compared" note | VersionChangesView.swift › `detail`, `marked` | drawing only | part · tested (what was taken out and put in, read as [-…-] and {+…+}); compiled (struck red, green; the "only the start" note) |
| DO-63 | Part detail as pages: Before / Now pictures side by side; click a picture opens it full size | VersionChangesView.swift › `PagePicture` | drawing only (`NSWorkspace.open`) | compiled |
| DO-64 | Notes shown: "not compared" reason; "Every page says the same words…" when nothing changed; error text | VersionChangesView.swift › `note`, `compared` | drawing only | tested ("Not compared: …" with its reason; "Every … says the same words as in the version before.") |
| DO-65 | After rename the renamed document stays selected; after list change the selection is pruned and the first document selected if none | NodeDetailView.swift › `rename()`, `.onChange(model.documents)`, `.onAppear` | drawing only | part · tested (what left the list is no longer chosen; a renamed document stays chosen: BUG-068); the first document is not chosen by itself |

### 5.3 Files

| # | Screen or action | Swift source | Model call | GPUI app |
|---|---|---|---|---|
| F-01 | Split: list (ideal 520, min 300, collapsible) / preview (min 300) | FilesTab.swift › `FilesTab` (`SplitPanes "split.files"`) | drawing only | tested (ideal 520, at least 300 and 300; the width kept; closed and opened) · 2026-12-14 (BUG-072): the fold is upstream's chevron at the top of the divider, there with or without an item shown, and a 22-pt strip with it while the list is closed (`Shell::beside_list`); until then it was a "Hide List" word in the viewer's header only, missing with nothing shown and gone for good once the list was closed and the viewer closed |
| F-02 | View picker Tree / List (List = files only, with parent path) | FilesTab.swift › `FilesTab` | drawing only | tested |
| F-03 | Filter menu ▸ Everything | FilesTab.swift › `FilesTab` | drawing only | tested |
| F-04 | Filter menu ▸ Not Marked | FilesTab.swift › `FilesTab` | drawing only | tested (a folder is listed for what it holds) |
| F-05a | Filter menu ▸ Documents (only files marked so) | FilesTab.swift › `FilesTab` | drawing only | tested |
| F-05b | Filter menu ▸ Meetings (only files marked so) | FilesTab.swift › `FilesTab` | drawing only | tested |
| F-05c | Filter menu ▸ Emails (only files marked so) | FilesTab.swift › `FilesTab` | drawing only | tested |
| F-05d | Filter menu ▸ Attachments (only files marked so) | FilesTab.swift › `FilesTab` | drawing only | tested |
| F-06 | Filter menu ▸ Show Hidden (n) toggle | FilesTab.swift › `FilesTab` | `model.showHidden` | tested (the menu's item with the count; the button of the empty state compiled) |
| F-07 | "n selected" label | FilesTab.swift › `FilesTab` | drawing only | tested |
| F-08a | Mark As ▸ Document (selected files) | FilesTab.swift › `FilesTab` | `model.mark(chosen, as: .document)` | tested |
| F-08b | Mark As ▸ Meeting (selected files) | FilesTab.swift › `FilesTab` | `model.mark(chosen, as: .meeting)` | tested |
| F-08c | Mark As ▸ Email (selected files) | FilesTab.swift › `FilesTab` | `model.mark(chosen, as: .email)` | tested |
| F-08d | Mark As ▸ Attachment (selected files) | FilesTab.swift › `FilesTab` | `model.mark(chosen, as: .attachment)` | tested |
| F-09 | Mark As ▸ Not Marked | FilesTab.swift › `FilesTab` | `model.mark(chosen, as: nil)` | tested |
| F-10 | New Folder… (in the selected folder / the selected file's folder / top) | FilesTab.swift › `startFolder` | `model.makeFolder(path)` | tested (at the top, in a folder from its menu, and from the bar beside the chosen file) |
| F-11 | Expand All (tree view, when folders exist) | FilesTab.swift › `FilesTab` | drawing only (`closed = []`) | tested |
| F-12 | Collapse All | FilesTab.swift › `FilesTab` | drawing only | tested |
| F-13 | Paste (into the selected folder / file's folder / node folder) | FilesTab.swift › `paste(into:)` | `model.paste(intoFilesOf:)` | tested (text, into the chosen folder); compiled (copied files, a picture) |
| F-14 | Edit ▸ Paste while the list is in use | FilesTab.swift › `.onPasteCommand` | `model.paste(intoFilesOf:)` | tested |
| F-15 | Refresh | FilesTab.swift › `FilesTab` | `model.refresh()` | tested |
| F-16 | Folder (shows the node's folder in the Finder) | FilesTab.swift › `FilesTab` | `model.openFile(detail.folder)` | tested |
| F-17 | Row: chevron (tree) to open/close a folder; icon (eye.slash when hidden here); name; note mark; "n marked inside" badge on a closed folder; size; role capsule (filled = own mark, outlined = inherited) | FilesTab.swift › `FileRowView` | drawing only | seen (an icon by kind, folders' chevrons as icons), tested (chevron, name, note mark, "n marked inside", size, the mark as a word) |
| F-18 | Drag rows (the row or the whole selection, paths joined by newlines) | FilesTab.swift › `dragged` | drawing only | tested (the row, or all the chosen ones) |
| F-19 | Drop rows on a folder row: moves them into it (opens the folder) | FilesTab.swift › `.dropDestination` | `model.move(paths, to: folder)` | tested |
| F-20 | Key ← / →: close/open folder, ← on a file or closed folder goes to the parent (tree view) | FilesTab.swift › `arrow(left:)` | drawing only | tested |
| F-21 | Key Return: rename the single selected item | FilesTab.swift › `.onKeyPress(.return)` | `model.rename(file, to:)` | tested |
| F-22 | Delete key: asks to trash the selected (see D-12) | FilesTab.swift › `.onDeleteCommand` | `model.remove(files)` | tested (⌫; ⌘⌫ and Delete compiled) |
| F-23 | ⌘C: copies full paths of the selection | FilesTab.swift › `.onCopyCommand` | drawing only | tested |
| F-24 | Context ▸ Paste into “<folder>” (folders) | FilesTab.swift › contextMenu | `model.paste(intoFilesOf:)` | tested |
| F-25a | Context ▸ Mark as Document (row or selection) | FilesTab.swift › contextMenu | `model.mark(targets, as: .document)` | tested (Mark As ▸ Document of one row marks all the chosen) |
| F-25b | Context ▸ Mark as Meeting (row or selection) | FilesTab.swift › contextMenu | `model.mark(targets, as: .meeting)` | tested |
| F-25c | Context ▸ Mark as Email (row or selection) | FilesTab.swift › contextMenu | `model.mark(targets, as: .email)` | tested |
| F-25d | Context ▸ Mark as Attachment (row or selection) | FilesTab.swift › contextMenu | `model.mark(targets, as: .attachment)` | tested |
| F-26 | Context ▸ Not Marked | FilesTab.swift › contextMenu | `model.mark(targets, as: nil)` | tested |
| F-27a | Context ▸ Show Again (item hidden itself) | FilesTab.swift › contextMenu | `model.hide(files, false)` | tested |
| F-27b | Context ▸ Hide | FilesTab.swift › contextMenu | `model.hide(files, true)` | tested (one row); compiled (several) |
| F-27c | Context: text "Hidden with the folder it is in" (no action) | FilesTab.swift › contextMenu | drawing only | tested (an item that does nothing) |
| F-28 | Context ▸ Open | FilesTab.swift › contextMenu | `model.openFile` | tested |
| F-29 | Context ▸ Show in Finder | FilesTab.swift › contextMenu | `model.showInFinder` | tested |
| F-30 | Context ▸ Open in cmux (folders) | FilesTab.swift › contextMenu | `model.openInCmux` | tested (the program the setting names, on that folder; not started by the test) |
| F-31 | Context ▸ Copy Path / Copy N Paths | FilesTab.swift › `copyPaths` | drawing only (pasteboard) | tested (by ⌘C); compiled (the menu's item) |
| F-32 | Context ▸ Copy Path in the Node / Copy N Paths in the Node | FilesTab.swift › `copyPaths(full: false)` | drawing only | tested |
| F-33 | Context ▸ Add Note… / Edit Note… | FilesTab.swift › contextMenu | `model.editNote(...)` | tested (a file's note, saved with ⌘Return) |
| F-34 | Context ▸ Rename… | FilesTab.swift › `startRename` | `model.rename(file, to:)` | tested |
| F-35 | Context ▸ New Folder in “<folder>”… / New Folder Here… | FilesTab.swift › `startFolder` | `model.makeFolder` | tested (beside a file: the sheet; Escape) |
| F-36 | Context ▸ Move To / Move N To ▸ The Top of the Node | FilesTab.swift › contextMenu | `model.move(paths, to: "")` | tested |
| F-37 | Context ▸ Move To ▸ <each folder not inside the moved ones> | FilesTab.swift › contextMenu | `model.move(paths, to: folder)` | seen (the submenus "Mark As" and "Move To"), tested (two chosen files into a folder) |
| F-38 | Context ▸ Move to Trash… / Move N to Trash… | FilesTab.swift › contextMenu | `model.remove(files)` (after D-12) | tested (one row); compiled (several) |
| F-39 | Preview pane (single file): name, Open, Show in Finder, then the document viewer | FilesTab.swift › `preview` | `model.openFile`, `model.showInFinder`; see section 6 | tested (the name, Open, Show in Finder, the viewer) |
| F-40 | Empty states: "No files"; "Everything here is hidden" with "Show Hidden"; "Select a file" / "n selected" | FilesTab.swift › `FilesTab` | `model.showHidden = true` | tested ("No files", "Everything here is hidden" with its Show Hidden, "Select a file", "n selected") |
| F-41 | Reveal: a file asked for from Documents is selected, its folders opened, filters/Show Hidden adjusted, scrolled to | FilesTab.swift › `reveal()` | drawing only (`model.fileToShow`) | tested (chosen, shown, every filter off; its folders open; scrolled into view) |

### 5.4 Emails

| # | Screen or action | Swift source | Model call | GPUI app |
|---|---|---|---|---|
| E-01 | Split: list (ideal 340, min 240, collapsible) / reading pane (min 360) | EmailsTab.swift › `EmailsTab` (`SplitPanes "split.emails"`) | drawing only | tested (ideal 340, at least 240 and 360; the width kept apart; closed) · 2026-12-14 (BUG-072): the fold is upstream's chevron at the top of the divider, there with or without an item shown, and a 22-pt strip with it while the list is closed (`Shell::beside_list`); until then it was a "Hide List" word in the viewer's header only, missing with nothing shown and gone for good once the list was closed and the viewer closed |
| E-02 | Bar: New Folder… | MailFolders.swift › `NewMailFolderButton` | `model.sheet = .mailFolder(.new)` | tested |
| E-03 | Bar: Expand All (when a conversation has >1 message) | EmailsTab.swift › `EmailsTab` | drawing only | tested |
| E-04 | Bar: Collapse All | EmailsTab.swift › `collapseAll()` | drawing only | tested (what was chosen inside a conversation is the conversation after) |
| E-05 | Bar: Newest First / Oldest First (order of messages in a conversation, list and reader; app-wide) | EmailsTab.swift › `orderButton`, `flipOrder` | drawing only (memory `view.emails.oldestFirst`) | tested (list and conversation; kept in the preferences) |
| E-06 | Bar: Hidden menu ▸ Show Hidden (n) | EmailsTab.swift › `EmailsTab` | `model.showHidden` | tested |
| E-07 | Hidden menu ▸ Show Only the Hidden (not remembered; reset on node change) | EmailsTab.swift › `onlyHidden` | drawing only | tested (not kept; off again at another node) |
| E-08 | Hidden menu ▸ Hide the N Invitation(s) | EmailsTab.swift › `EmailsTab` | `model.hideEmails(invitations, true)` | tested |
| E-09 | Hidden menu ▸ Show All Again | EmailsTab.swift › `EmailsTab` | `model.hideEmails(hidden, false)` | tested |
| E-10 | Bar: Clean Disclaimers… (all listed emails, scope = node title) | EmailsTab.swift › `EmailsTab` | `model.sheet = .cleanDisclaimers(listed, scope:)` | tested (all the listed emails, the node's title in the sheet's title) |
| E-11 | Bar: Add Email… (opens the Add Emails window for this node) | EmailsTab.swift › `EmailsTab` | `model.emailTarget = selectedItem` | tested |
| E-12 | List: mail folder rows first (chevron, folder icon, name, count); then conversations in no folder | EmailsTab.swift › `groups`, `folderRow` | drawing only | tested (folders first with their count, then the conversations in no folder); compiled (their icons) |
| E-13 | Folder row: click chevron or double-click opens/closes (remembered per node, shared with Attachments) | EmailsTab.swift › `folderRow` | drawing only (memory `view.mailfolders.open.<node>`) | tested (a click on the chevron opens and closes, a click on the row chooses it, a double click opens and closes it; kept per node, shared with Attachments) |
| E-14 | Folder row: drop emails on it to file them | EmailsTab.swift › `folderRow.dropDestination`, MailFolders.swift › `MailDrag` | `model.moveEmails(_:to:)` | tested |
| E-15 | Folder row context ▸ Rename “<name>”… | MailFolders.swift › `MailFolderMenu` | `model.sheet = .mailFolder(.rename)` | tested |
| E-16 | Folder row context ▸ Remove “<name>”… | MailFolders.swift › `MailFolderMenu` | `model.sheet = .mailFolder(.remove)` | tested (the folder goes, its emails stay) |
| E-17 | Folder row context ▸ New Folder… | MailFolders.swift › `MailFolderMenu` | `model.sheet = .mailFolder(.new)` | tested |
| E-18 | Empty open folder: "Empty: drag emails here" | EmailsTab.swift › `EmailsTab` | drawing only | tested |
| E-19 | Conversation row: chevron (expand/collapse; collapsing moves selection to the conversation), subject, message count, people · latest date | EmailsTab.swift › `threadRow`, `toggle` | drawing only (memory `view.emails.open.<node>`) | tested (chevron, subject, count, people · latest date; kept per node; closing moves the choice to the conversation) |
| E-20 | Selecting a conversation row: reader shows all its messages open | EmailsTab.swift › `.onChange(selected)` | drawing only | seen, tested (all its messages as cards, open, each with its text: meeting card, links, quotes folded) |
| E-21 | Message row: sender, note mark, invitation (calendar) mark, hidden mark, attachment count; subject (not nested); date (· node and folder tag for sub-nodes); dimmed when hidden | EmailsTab.swift › `row` | drawing only | part · seen, tested (sender or subject, date, dimmed when hidden; a note, an invitation, hidden and attachments with their count as icons); compiled (the node of an email from a node inside) |
| E-22 | Rows draggable (one email or a whole conversation) | EmailsTab.swift › `threadItems` | drawing only | part · tested (one email dragged); compiled (a whole conversation) |
| E-23 | Email context ▸ Add Note… / Edit Note… | EmailsTab.swift › `noteMenu` | `model.editNote(...)` | tested (the sheet; Escape) |
| E-24 | Email context ▸ Show in Finder | EmailsTab.swift › `noteMenu` | `model.showInFinder(email.body)` | tested |
| E-25 | Email / conversation context ▸ Move to Folder ▸ <folder> | MailFolders.swift › `MoveEmailsMenu` | `model.moveEmails(own, to: name)` | tested (a conversation; the folders in a submenu "Move to Folder"); compiled (one email, several) |
| E-26 | … Move to Folder ▸ No Folder | MailFolders.swift › `MoveEmailsMenu` | `model.moveEmails(own, to: nil)` | tested |
| E-27 | … Move to Folder ▸ New Folder… (creates and moves) | MailFolders.swift › `MoveEmailsMenu` | `model.sheet = .mailFolder(.new, emails:)` | tested (the form's button says "Create and Move") |
| E-28 | Email context ▸ Hide / Show Again | EmailsTab.swift › `hideMenu` | `model.hideEmails(_, _)` | tested (one row, the card's button too); compiled (several) |
| E-29 | Conversation context ▸ Hide the Conversation / Show Its Hidden Messages Again | EmailsTab.swift › `hideMenu(whole: true)` | `model.hideEmails(_, _)` | tested |
| E-30 | Reading pane header: subject, "n messages", order button, Clean Disclaimers… (conversation) | EmailsTab.swift › `reader` | `model.sheet = .cleanDisclaimers(thread.messages, nil)` | seen, tested (subject, "n messages"; the order button turns the messages round, the chosen one kept open; Clean Disclaimers… for the whole conversation: BUG-070) |
| E-31 | Email card header (click toggles open/closed): sender, to/cc when open or preview when closed, attachment count, date | EmailsTab.swift › `EmailCard` | drawing only | seen, tested (a click on a card's head opens or closes it: sender, "to …, cc …" when open, the start of its text when closed, attachments, date) |
| E-32 | Card: user's note line | EmailsTab.swift › `EmailCard` | drawing only | seen |
| E-33 | Card: meeting card (invitation or Teams block): When, Where, Meeting ID, Passcode, By phone; "Join" button | EmailsTab.swift › `MeetingCard` | `model.openLink(join)` | tested (the card: When, Where, Meeting ID; "Join" gives its Teams address, not opened by the test); compiled (Passcode, By phone) |
| E-34 | Card: own text with links clickable | EmailsTab.swift › `EmailCard` (`EmailLinks.attributed`) | drawing only | tested (a link's words open its address, through the guard of `open_link`) |
| E-35 | Card: "Show / Hide the earlier messages it quotes" (quoted text indented with one bar per depth) | EmailsTab.swift › `EmailCard` | drawing only | tested (folded, shown, its depth marked by bars) |
| E-36 | Card: attachment buttons (name · size) open the file | EmailsTab.swift › `EmailCard` | `model.openFile(attachment.file)` | tested (the card's attachment buttons open the file in its program, written down by the test) |
| E-37 | Attachment button context ▸ Add Note… / Edit Note… | EmailsTab.swift › `EmailCard` | `model.editNote(...)` | tested (the button's menu: Add Note… opens the note sheet) |
| E-38 | Attachment button context ▸ Move to Trash… | EmailsTab.swift › `EmailCard` | `model.pendingTrash = .attachments` | tested (the button's menu: Move to Trash… asks) |
| E-39 | Card: Open in Outlook (when a web link exists) | EmailsTab.swift › `EmailCard` | `model.openLink(email.webLink)` | seen (the button); compiled |
| E-40 | Card: Show in Finder | EmailsTab.swift › `EmailCard` | `model.showInFinder(email.body)` | tested (the same act as E-24) |
| E-41 | Card: Clean Disclaimers… (this email) | EmailsTab.swift › `EmailCard` | `model.sheet = .cleanDisclaimers([email], nil)` | tested |
| E-42 | Card: Restore Original Text (only when cleaned) | EmailsTab.swift › `EmailCard` | `model.restoreText(email)` | tested (from the row's menu; the card's button is the same act) |
| E-43 | Card: Move to Trash… (saved copy; asks, see D-03) | EmailsTab.swift › `EmailCard` | `model.pendingTrash = .email(email)` | tested (asks; Escape) |
| E-44 | Selecting a message scrolls the reader to it; flipping order keeps it in view | EmailsTab.swift › `reader` | drawing only | part · tested (a message chosen in the list is read in its conversation, open with its card, the others closed); compiled (scrolled to it, and again when the order turns) |
| E-45 | The selected email / conversation is told to the assistant; cleared when the tab disappears | EmailsTab.swift › `tellAssistant`, `.onDisappear` | `model.mailSelection` → `assistant.setMailSelection` | tested (an email, a conversation); compiled (cleared when another tab is shown) |
| E-46 | Reveal: an email asked for elsewhere (attachment "Show Email", narrative) opens its folder and conversation, turns Show Hidden on if hidden, selects and scrolls | EmailsTab.swift › `reveal()`, `scroll` | drawing only (`model.emailToShow`) | tested (from an attachment's "Show Email": chosen and read); compiled (its folder and conversation open, Show Hidden turned on, scrolled into view) |
| E-47 | Empty states: "No emails saved"; "Select an email" | EmailsTab.swift › `EmailsTab` | drawing only | tested |
| E-48 | Disclaimers sheet (see D-20…D-31) | DisclaimerSheet.swift | `model.findDisclaimers`, `model.removeDisclaimers` | tested (see D-20 … D-31) |
| E-49 | Add Emails window: search field (prompt "Words, from:anna, subject:budget, has:attachment…"), Return or "Search" | AddEmailWindow.swift › `AddEmailView.searchBar`, `search` | `model.searchMailbox(_:notIn:)` | tested (Return, and the button) |
| E-50 | Add Emails: results grouped by conversation (section header with "Select All" / "Deselect"); single messages as rows | AddEmailWindow.swift › `resultRows`, `threadHeader` | drawing only | tested (the header with its count and "Select All" / "Deselect"; a single message as a row) |
| E-51 | Add Emails: result row (sender, attachment mark, date, subject, preview, "Saved in <node>" after adding elsewhere) | AddEmailWindow.swift › `row` | drawing only | seen, tested (sender, attachment mark, date, subject, preview, chosen or not, "Saved in <node>") |
| E-52 | Add Emails: "Only the newest N emails…" note at the search size limit | AddEmailWindow.swift › `resultList` | drawing only (`AppModel.mailboxSearchSize`) | compiled (the stand-in mailbox has two messages) |
| E-53 | Add Emails: the email last added to the selection is read and shown on the right (subject, "Already saved in", From/To/Cc/Sent/Folder, attachments, Open in Outlook link, text, quoted toggle) | AddEmailWindow.swift › `details`, `read`, `MailboxPeekView` | `model.peekMailbox(id)` | part · seen, tested (subject, "Already saved in", From / To / Sent / Folder, attachments, the text; a click chooses one email, with ⌘ it joins the others); compiled (Cc, the quoted toggle); "Open in Outlook" seen as a link and never run |
| E-54 | Add Emails footer: "The whole conversation" toggle | AddEmailWindow.swift › `footer` | drawing only | tested (one call brings the whole conversation) |
| E-55 | Add Emails footer: "With attachments" toggle (on by default) | AddEmailWindow.swift › `footer` | drawing only | tested (on to begin with; turned off, no attachment is saved) |
| E-56 | Add Emails footer: Note field | AddEmailWindow.swift › `footer` | drawing only | compiled |
| E-57 | Add Emails footer: progress "Email/Conversation i of n…" | AddEmailWindow.swift › `footer` | drawing only | compiled |
| E-58 | Add Emails footer: "Add to Another Node" ▸ <node path> (saves there, window stays, rows marked) | AddEmailWindow.swift › `add(to:elsewhere: true)` | `model.addEmails(_:to:thread:attachments:note:)` | tested (through the menu's action) |
| E-59 | Add Emails footer: "Cancel" / "Done" (Escape) closes the window | AddEmailWindow.swift › `footer` | drawing only (`dismissWindow`) | seen, tested (Escape; "Cancel" becomes "Done") |
| E-60 | Add Emails footer: "Add Email" / "Add N Emails" (Return); closes the window on success | AddEmailWindow.swift › `add(to:)` | `model.addEmails(...)` | tested (Return; with nothing chosen it adds nothing and the window stays) |
| E-61 | Add Emails: states "Searching the mailbox…", "The search failed", "Nothing found" / "Search your work mailbox", "No node chosen" | AddEmailWindow.swift › `resultList`, body | drawing only | tested ("Search your work mailbox", "Nothing found"); compiled ("Searching the mailbox…", "The search failed"); "No node chosen" cannot happen: the window opens only on a node |
| E-62 | Gather sheet and collect sheet (see D-35…D-43); "Nothing new" / "All are there already" alerts (D-44, D-45) | Sheets.swift › `GatherSheet`, `CollectSheet`; NodeDetailView.swift › header alerts | `model.gatherMail`, `model.collectMail` | tested (see D-35 … D-45) |
| E-63 | Mailbox folder sheet (see D-46…D-50) | Sheets.swift › `MailboxFolderSheet` | `model.mailboxFolders()`, `model.setMailboxFolder` | part · see D-46 … D-50 (three tested, three in part) |

### 5.5 Attachments

| # | Screen or action | Swift source | Model call | GPUI app |
|---|---|---|---|---|
| A-01 | Bar: "Review Old Versions (n)…" (only when proposals exist) | NodeDetailView.swift › `AttachmentsTab` | `model.sheet = .attachmentReview` | seen, tested (there only when the tool proposes any; the count) |
| A-02 | Bar: New Folder… | MailFolders.swift › `NewMailFolderButton` | `model.sheet = .mailFolder(.new)` | tested |
| A-03 | Table columns Name / Size / Email / From / Sent / Node; click a header sorts, again reverses (remembered app-wide) | NodeDetailView.swift › `tableRows`, `sortOrder` | drawing only (memory `view.attachments.sort`) | tested (Size, both ways; kept in the preferences); compiled (the other columns); a row's facts stand in one line, not under the columns |
| A-04 | Folder rows (disclosure, count of files) with their attachments; open state per node shared with Emails | NodeDetailView.swift › `tableRows`, `isOpen` | drawing only (`view.mailfolders.open.<node>`) | tested (count of files, open or closed, shared with Emails) |
| A-05 | History row (disclosure) with archived attachments | NodeDetailView.swift › `tableRows` | drawing only | tested |
| A-06 | Name cell: document mark (filled icon), note mark, pin when filed apart from its email | NodeDetailView.swift › `tableRows` | drawing only | tested (a document, a note and "filed apart from its email" as icons) |
| A-07 | Email cell click: shows the email in Emails | NodeDetailView.swift › `tableRows` | `model.showEmail(of:)` | seen, tested (the email's icon at the row's end, its subject as the hint: a click shows the email in Emails, chosen and read) |
| A-08 | Drag attachment rows; drop on a folder row files them | NodeDetailView.swift › `tableRows` | `model.moveAttachments(_:to: .folder)` | tested (one row; the chosen rows go together) |
| A-09 | Double-click / Return (primary action): folder or History row opens/closes; file opens | NodeDetailView.swift › `primaryAction` | `model.openFile` | tested (a click opens or closes a folder or History; Return and a double click open a file) |
| A-10 | Context (History row only) ▸ Move All Back From History | NodeDetailView.swift › `contextMenu(forSelectionType:)` | `model.archiveAttachments(_, false)` | tested |
| A-11a | Context (one folder row) ▸ Rename “<name>”… | MailFolders.swift › `MailFolderMenu` | `model.sheet = .mailFolder(.rename)` | tested |
| A-11b | Context (one folder row) ▸ Remove “<name>”… | MailFolders.swift › `MailFolderMenu` | `model.sheet = .mailFolder(.remove)` | tested |
| A-11c | Context (one folder row) ▸ New Folder… | MailFolders.swift › `MailFolderMenu` | `model.sheet = .mailFolder(.new)` | tested |
| A-12 | Context (files) ▸ Open | NodeDetailView.swift › contextMenu | `model.openFile` | tested |
| A-13 | Context ▸ Show in Finder | NodeDetailView.swift › contextMenu | `model.showInFinder` | tested |
| A-14 | Context ▸ Show Email (one file) | NodeDetailView.swift › contextMenu | `model.showEmail(of:)` | tested |
| A-15 | Context ▸ Add Note… / Edit Note… (one file) | NodeDetailView.swift › contextMenu | `model.editNote(...)` | tested (the sheet; Escape) |
| A-16 | Context ▸ Mark as Document / Mark N as Documents | NodeDetailView.swift › contextMenu | `model.markAttachments(_, document: true)` | tested (two chosen) |
| A-17 | Context ▸ Not a Document / Not Documents | NodeDetailView.swift › contextMenu | `model.markAttachments(_, document: false)` | tested |
| A-18 | Context ▸ Move to Folder ▸ <folder> | MailFolders.swift › `MoveAttachmentsMenu` | `model.moveAttachments(_, to: .folder)` | tested (two chosen; items of the row's menu) |
| A-19 | … Move to Folder ▸ With Its Email | MailFolders.swift › `MoveAttachmentsMenu` | `model.moveAttachments(_, to: .withEmail)` | tested |
| A-20 | … Move to Folder ▸ No Folder | MailFolders.swift › `MoveAttachmentsMenu` | `model.moveAttachments(_, to: .none)` | tested |
| A-21 | … Move to Folder ▸ New Folder… (creates and moves) | MailFolders.swift › `MoveAttachmentsMenu` | `model.sheet = .mailFolder(.new, files:)` | tested |
| A-22 | Context ▸ Move to History | NodeDetailView.swift › contextMenu | `model.archiveAttachments(_, true)` | tested (two chosen) |
| A-23 | Context ▸ Move Back From History | NodeDetailView.swift › contextMenu | `model.archiveAttachments(_, false)` | tested |
| A-24 | Context ▸ Move to Trash… / Move N to Trash… | NodeDetailView.swift › `trash` | `model.pendingTrash = .attachments` | tested (one row and two, asked first) |
| A-25 | Context (empty space) ▸ New Folder… | NodeDetailView.swift › contextMenu | `model.sheet = .mailFolder(.new)` | tested (the empty space's menu: New Folder… makes a folder) |
| A-26 | Delete key on selected files: asks to trash | NodeDetailView.swift › `.onDeleteCommand` | `model.pendingTrash = .attachments` | tested |
| A-27 | Reveal: an attachment asked for from Documents opens its folder/History, selects and scrolls (0.15 s later) | NodeDetailView.swift › `reveal()` | drawing only (`model.attachmentToShow`) | tested (its folder opens and it is chosen); compiled (History; scrolled into view) |
| A-28 | Empty state "No attachments" | NodeDetailView.swift › `AttachmentsTab` | drawing only | tested |
| A-29 | Review sheet (see D-52…D-57) | Sheets.swift › `AttachmentReviewSheet` | `model.settleReview(archive:keep:)` | tested (see D-52 … D-57) |

### 5.6 Meetings

| # | Screen or action | Swift source | Model call | GPUI app |
|---|---|---|---|---|
| M-01 | Bar: Newest First / Oldest First (remembered, shared with the link sheet) | NodeDetailView.swift › `MeetingsTab` | drawing only (memory `view.meetings.newestFirst`) | tested (kept in the preferences); the link sheet has no order of its own yet |
| M-02 | Bar: Refresh (spinner while reading) | NodeDetailView.swift › `reload` | `model.reloadMeetings()` | part · tested (the button reads the meetings again); compiled (its spinner and "Reading…" meanwhile) |
| M-03 | Bar: Link Meeting… | NodeDetailView.swift › `MeetingsTab` | `model.sheet = .linkMeeting` | seen, tested |
| M-04 | Row: state icon (ok / warning), name, place capsule (Reference / In this node / In <node>), date · node · attachments, folder path, note, "not found" / "several folders" warnings | NodeDetailView.swift › `MeetingsTab`, `place`, `caption` | drawing only | part · compiled (an icon, name, place as words, date · node · attachments, folder, note, "not found" / "several folders") |
| M-05 | Row: Transcript (one file) | NodeDetailView.swift › `MeetingsTab` | `model.openFile(meeting.transcript)` | tested (the transcript opens as a file) |
| M-06 | Row: Transcript menu ▸ My Side (microphone) / The Others (system) / file name | NodeDetailView.swift › `MeetingsTab` | `model.openFile(file)` | tested (Transcript ▸ My Side (microphone) / The Others (system) open each file: BUG-069) |
| M-07 | Row: Minutes | NodeDetailView.swift › `MeetingsTab` | `model.openFile(meeting.minutes)` | tested (Minutes opens the file) |
| M-08 | Row: Move Back (recording held by this node) | NodeDetailView.swift › `MeetingsTab` | `model.moveRecording(_, back: true)` | tested (in the row's menu) |
| M-09 | Row: Move In (asks, see D-63) | NodeDetailView.swift › `MeetingsTab` | `model.moveRecording(_, back: false)` | tested (in the row's menu; asked first) |
| M-10 | Row: Studio (open in untype studio) | NodeDetailView.swift › `MeetingsTab` | `model.openInStudio(meeting)` | tested (against a stand-in untype studio, on the recording) |
| M-11 | Row: Folder | NodeDetailView.swift › `MeetingsTab` | `model.openFile(meeting.path)` | tested |
| M-12 | Context ▸ Open in untype studio | NodeDetailView.swift › contextMenu | `model.openInStudio` | tested (the same act as M-10) |
| M-13 | Context ▸ Show in Finder | NodeDetailView.swift › contextMenu | `model.showInFinder(meeting.path)` | tested |
| M-14 | Context ▸ Move the Recording Back to the Meetings Folder | NodeDetailView.swift › contextMenu | `model.moveRecording(_, back: true)` | tested |
| M-15 | Context ▸ Move the Recording Into This Node’s Folder… (asks) | NodeDetailView.swift › contextMenu | `model.moveRecording(_, back: false)` | tested |
| M-16 | Context ▸ Remove the Link (disabled while held by this node) | NodeDetailView.swift › contextMenu | `model.unlink(meeting)` | compiled (left out while the node holds the recording) |
| M-17 | Empty state "No meetings linked" | NodeDetailView.swift › `MeetingsTab` | drawing only | tested |
| M-18 | Link Meeting sheet: filter field (name, folder or date), "Not linked anywhere" toggle (remembered), Newest/Oldest First | Sheets.swift › `LinkMeetingSheet` | `model.availableMeetings()` | part · seen, tested (the field, "Not linked anywhere" remembered); compiled (the order button, not remembered and not shared with the tab) |
| M-19 | Link sheet: list of recordings, multi-select; each with date, minutes, holder, folder, linked-in nodes | Sheets.swift › `LinkMeetingSheet` | drawing only | part · seen, tested (a click chooses or lets go, any number); date, minutes, holder, folder and linking nodes in one line, of which only the date was seen |
| M-20 | Link sheet: Note field (same for all chosen) | Sheets.swift › `LinkMeetingSheet` | drawing only | seen (the field), tested |
| M-21 | Link sheet: "Also move the recording(s) into this node's folder" toggle (remembered) + explanation | Sheets.swift › `LinkMeetingSheet` | drawing only (memory `view.meetings.move`) | seen (the tick and the explanation), tested (moved; remembered) |
| M-22 | Link sheet: "Link" / "Link N" / "Link and Move" (Return) | Sheets.swift › `LinkMeetingSheet` | `model.linkMeetings(_:note:move:)` | seen ("Link", "Link 2", Return), tested ("Link and Move"; Return with nothing chosen does nothing) |
| M-23a | Link sheet: "Cancel" (Escape) | Sheets.swift › `SheetFrame` | drawing only | tested |
| M-23b | Link sheet states: "Reading untype's meetings…", "Cannot read the meetings" | Sheets.swift › `LinkMeetingSheet` | drawing only | compiled |

### 5.7 Workstreams

| # | Screen or action | Swift source | Model call | GPUI app |
|---|---|---|---|---|
| WS-01 | Top line: "n workstream(s) named by the assistant · n versions" or "Lines found by comparing…" | NodeDetailView.swift › `WorkstreamsTab` | drawing only | tested ("Lines found by comparing…"); compiled ("n workstream(s) named by the assistant · n versions") |
| WS-02 | "Ask the Assistant…": shows the assistant if hidden and writes the request in its input (not sent) | NodeDetailView.swift › `WorkstreamsTab` | `model.toggleAssistant()`, `assistant.draft =` | tested |
| WS-03 | "Update": writes and reloads the page | NodeDetailView.swift › `load()` | `model.workstreamPage()` | tested |
| WS-04 | Page shown in a web view (scripts on, no network), opened at `#v=<focus>&hidden=1&tall=…` | NodeDetailView.swift › `address`; HTMLView.swift › `HTMLView` | drawing only | part · seen (in the guarded page view); tested (the address: `v=`, `hidden=1`, `tall=`) |
| WS-05 | States: "Reading the documents…", "No workstreams to show" | NodeDetailView.swift › `WorkstreamsTab` | drawing only | part · seen ("Writing the page…"); the page's own problem is said in its place |
| WS-06 | Page request `pictures` (pages of versions as pictures); answer sent back to the page | NodeDetailView.swift › `answer` | `model.workstreamPictures(_:pages:)` | part · tested (asked and answered with its id); the pages themselves not drawn in a test (no PDF of the stand-in mailbox has pages) |
| WS-07 | Page request `showHidden` (the page's own switch) → app-wide Show Hidden | NodeDetailView.swift › `answer` | `model.showHidden =` | tested |
| WS-08 | Page request `tall` (lanes made taller) → remembered per node | NodeDetailView.swift › `answer` | drawing only (memory `view.workstreams.tall.<node>`) | tested (kept for the node, only the page's own lanes, given back in the address) |
| WS-09 | Page request `hide` (hide / show workstreams or versions listed on the page); replies ok | NodeDetailView.swift › `answer` | `model.hideWorkstreams(_, _)` | tested (the reply, ok and refused) |
| WS-10 | Page right-click menu on a version: mark / unmark as document | NodeDetailView.swift › `answer` (`mark`) | `model.markAttachments(_, document:)` then reload | tested |
| WS-11 | Right-click: to History (no earlier versions) | NodeDetailView.swift › `answer` (`archive`) | `model.archiveAttachments(_, true)` then reload | tested |
| WS-12 | Right-click: earlier versions to History (asks, see D-64) | NodeDetailView.swift › `answer`, `toArchive` | `model.archiveAttachments(_, true)` | tested (asked with the system's alert) |
| WS-13 | Right-click: back from History | NodeDetailView.swift › `answer` (`unarchive`) | `model.archiveAttachments(_, false)` | tested |
| WS-14 | Page requests `open` (a listed file opens in its app) and `email` (a listed email: goes to Emails with it selected) | NodeDetailView.swift › `answer` | `model.answer(message, of: WorkstreamPage)` | tested (`email`); compiled (`open`) |
| WS-15 | After an action the page is written again, opened on the version acted on | NodeDetailView.swift › `act` | `model.workstreamPage()` | tested (the page written again on the version acted on) |
| WS-16 | Opened from the narrative on a version (`versionToShow`) | NodeDetailView.swift › `load` | drawing only | tested |

### 5.8 Project Narrative

| # | Screen or action | Swift source | Model call | GPUI app |
|---|---|---|---|---|
| PN-01 | Top line: the narrative's standing text | StoryTab.swift › `StoryTab` | drawing only | seen, tested |
| PN-02 | "Ask the Assistant…": shows the assistant and writes the page's request into its input (disabled with no page or no emails) | StoryTab.swift › `StoryTab` | `model.toggleAssistant()`, `assistant.draft = page.request` | seen, tested |
| PN-03 | "Export…": save panel ("<title> – Project Narrative.html"), then shows the file in the Finder (only when written) | StoryTab.swift › `export()` | `model.exportStory(to:language:)`, `model.showInFinder` | tested (the file written where chosen; refused while there is no chapter); compiled (the save panel and the Finder) |
| PN-04 | "Update": rewrites and reloads the page | StoryTab.swift › `load()` | `model.storyPage()` | seen, tested |
| PN-05 | Page in a web view opened at `#nav=<w>&closed=1&lang=<l>` | StoryTab.swift › `address` | drawing only | seen (the language kept reaches the page after "Update"), tested (the address) |
| PN-06 | States "Reading the narrative…", "No narrative to show" | StoryTab.swift › `StoryTab` | drawing only | part · seen |
| PN-07 | Page request `language` (reader switches English / Greek) → remembered app-wide | StoryTab.swift › `HTMLView` handler | drawing only (memory `view.story.language`) | seen (kept in the preferences) |
| PN-08 | Page request `translate` → assistant shown with the translation request written | StoryTab.swift › handler | `assistant.draft = page.translationRequest(_)` | tested |
| PN-09 | Page request `nav` (chapter list width / closed) → remembered | StoryTab.swift › handler | drawing only (memory `view.story.nav`) | tested |
| PN-10 | Right-click on a file link: mark / unmark as document (reply ok) | StoryTab.swift › handler (`mark`) | `model.markAttachment(_:document:)` | tested (and one of another place refused) |
| PN-11 | Right-click: attachment to / from History | StoryTab.swift › handler (`archive`) | `model.archiveAttachment(_:archived:)` | tested |
| PN-12 | Right-click: document to / from History | StoryTab.swift › handler (`documentHistory`) | `model.archiveDocument(_:archived:)` | part · tested (the request reaches the tool and is answered); whether an attachment that is a document goes to the documents' History was not checked |
| PN-13 | Right-click on a version link: hide / show the version on the canvas | StoryTab.swift › handler (`hide`) | `model.hideWorkstreams(_, _)` | tested |
| PN-14 | Page requests `email` (a listed email: shown in the overlay), `version` (goes to Workstreams opened on it), `open` (a listed file opens) | StoryTab.swift › handler | `model.answer(message, of: StoryPage)` | tested (`email`, shown over the page); compiled (`version`, `open`) |
| PN-15 | Email overlay over the page: dimmed backdrop (click closes), subject | StoryTab.swift › `StoryEmailOverlay` | `model.storyEmail = nil` | tested (the email in the page's place, with its card, as decided: OTH-099) |
| PN-16 | Overlay: ‹ Earlier Message (← key) | StoryTab.swift › `go(_, -1)` | `model.storyEmail = id` | part · tested (← with the keys in the window); not seen with the keys in the page (after a click on a link of the page) |
| PN-17 | Overlay: "i of n" | StoryTab.swift › `StoryEmailOverlay` | drawing only | tested |
| PN-18 | Overlay: › Later Message (→ key) | StoryTab.swift › `go(_, 1)` | `model.storyEmail = id` | part · tested (→ with the keys in the window); not seen with the keys in the page |
| PN-19 | Overlay: "Show Among the Emails" (goes to Emails with it selected) | StoryTab.swift › `StoryEmailOverlay` | `model.revealEmail(id)` | tested |
| PN-20 | Overlay: Close (Escape) | StoryTab.swift › `close()` | `model.storyEmail = nil` | part · tested (Escape with the keys in the window); compiled (Close); not seen with the keys in the page |
| PN-21 | Overlay body: the same email card as in Emails, opened (all its card buttons work: E-31…E-43) | StoryTab.swift › `content` | see E-31…E-43 | tested (the same card as in Emails) |
| PN-22 | Overlay: "No such email" state | StoryTab.swift › `content` | drawing only | tested |

### 5.9 References

| # | Screen or action | Swift source | Model call | GPUI app |
|---|---|---|---|---|
| R-01 | Bar: Add Reference… | NodeDetailView.swift › `ReferencesTab` | `model.sheet = .addReference` | tested |
| R-02 | Section "Refers to": row (kind icon, title or "A node that no longer exists", path, note); click goes to the node | NodeDetailView.swift › `ReferencesTab.row` | `model.reveal(id)` | part · seen, tested ("Refers to" and "Referred to by" as sections; a row's title, or "A node that no longer exists"; its note); no kind icon |
| R-03 | "Refers to" row: remove (−) button | NodeDetailView.swift › `ReferencesTab` | `model.removeReference(to:)` | seen, tested (the − beside a reference takes it away; also in the row's menu) |
| R-04 | Section "Referred to by": row click goes to the node | NodeDetailView.swift › `ReferencesTab.row` | `model.reveal(id)` | tested |
| R-05 | Empty state "No references" | NodeDetailView.swift › `ReferencesTab` | drawing only | tested (the empty node's sentence with "Add Reference…") |
| R-06a | Add Reference sheet: node picker with Filter field (all nodes except this one) | Sheets.swift › `AddReferenceSheet`, `NodePicker` | drawing only | tested (every node but this one); compiled (the Filter field) |
| R-06b | Add Reference sheet: Note field (optional) | Sheets.swift › `AddReferenceSheet` | drawing only | tested |
| R-06c | Add Reference sheet: "Add" (Return) | Sheets.swift › `AddReferenceSheet` | `model.addReference(to:note:)` | tested |
| R-06d | Add Reference sheet: "Cancel" (Escape) | Sheets.swift › `SheetFrame` | drawing only | tested |

### 5.10 Search

| # | Screen or action | Swift source | Model call | GPUI app |
|---|---|---|---|---|
| SE-01 | Search field in the toolbar; Return searches (see W-15, W-16, W-18) | WorktreeApp.swift › `RootView.toolbar` | `model.runSearch()` | tested (a field of the Project Explorer, as decided; Return searches, "Also in meeting transcripts" kept) |
| SE-02 | Results replace the node pane: "n result(s) for …" / "Nothing found for …" | SidebarView.swift › `SearchResultsView` | drawing only | tested ("n result(s) for “…”", "Nothing found for “…”"; the results in the Explorer's place) |
| SE-03 | "Also in meeting transcripts" toggle re-runs the search | SidebarView.swift › `SearchResultsView` | `model.runSearch()` | tested |
| SE-04 | Result row (type icon, text, type · node) click: selects the node, opens the matching tab, clears the search | SidebarView.swift › `SearchResultsView`; AppModel.swift › `open(_:)` | `model.open(hit)` | tested (text, type · node, a click goes to the node); compiled (the icon by type) |

## 6 Document viewer

Used by Documents (`tab: "documents"`) and Files (`tab: "files"`). Every place shown is reported to the assistant (`model.viewing`).

| # | Screen or action | Swift source | Model call | GPUI app |
|---|---|---|---|---|
| V-01 | Text file read off the main thread (`TextContent.read`), keyed by file + version; blank, then a spinner after 0.25 s while waiting | FilePreview.swift › `DocumentReader.task`; RichText.swift › `Waiting` | drawing only | tested (read away from the window's thread); compiled (a spinner while reading) |
| V-02 | Markdown (.md, .markdown): drawn as a document (headings, lists, task boxes, quotes, tables, rules, coloured code blocks), lazily; part in view reported as fractions | RichText.swift › `TextFileView`, `MarkdownView(lazy:)`; WorktreeKit `TextContent` | `model.viewing = .part(from:to:text)` | seen (notes and a Markdown file drawn by the kit's view: marks inside a line, checklists, quotes, code; a file of 3.5 MB drawn a piece at a time where it is seen, the processor idle; no image fetched, only web and mail links), tested (pieces; links) |
| V-03 | Code file (language known by name): monospaced, line numbers, colouring done off the main thread, scrolls both ways | RichText.swift › `CodeView` | drawing only | part · compiled (monospaced; no line numbers or colours) |
| V-04 | csv / tsv / log / ini / toml / tex: monospaced without colouring | RichText.swift › `TextFileView` | drawing only | compiled (monospaced; no file is coloured in this build) |
| V-05 | Other plain text: selectable text, part in view reported | RichText.swift › `TextFileView` | `model.viewing = .part(...)` | part · seen (the text of Markdown files and notes is selected by a drag); compiled (plain text not selectable; part in view not reported) |
| V-06 | Long text (past `TextContent.drawLimit`, 2 MB): only its start drawn, with "The first X of Y are shown here. Open shows the whole file." | RichText.swift › `CutNotice` | drawing only | part · compiled (start only, with a notice) |
| V-07 | HTML file: Page / Source segmented picker | HTMLView.swift › `HTMLFileView` | drawing only | tested |
| V-08 | HTML: "Run its scripts" checkbox (disabled in Source; app-wide) | HTMLView.swift › `HTMLFileView` | drawing only (`view.html.scripts`) | tested (kept for every file; off, the page's policy allows no script); compiled (disabled in Source) |
| V-09 | HTML page: loaded from its file (reads neighbours), network blocked (http/https/ws/wss/ftp) before loading, non-persistent store; "cannot be shown safely" fallback | HTMLView.swift › `HTMLView.Coordinator.show/load` | drawing only | part · tested (the page or its problem); the same guarded view as the two pages: its own folder only, no network, nothing kept (seen there) |
| V-10 | HTML page: a clicked link opens in the browser / Finder (same-page anchors scroll) | HTMLView.swift › `decidePolicyFor` | drawing only (`NSWorkspace.open`) | compiled (a link to elsewhere is never followed in the view; a web or mail address is asked about first in the system's alert, the address shown whole, Return / Escape: tested, seen); same-page anchors stay |
| V-11 | HTML source: code view (with cut notice when long) | HTMLView.swift › `HTMLFileView` | drawing only | tested (cut notice compiled) |
| V-12 | PDF: PDFKit, single page continuous, auto-scaled; page in view (n of N and its text) reported on open and on every page change | FilePreview.swift › `PDFViewer` | `model.viewing = .page(n, of:text:)` | part · seen (pages as pictures from `file pictures`; page n of N shown); no text selection, as decided (OTH-099) |
| V-13 | Paged kinds (`DocumentView.paged`: docx, doc, odt, rtf, pptx, ppt, odp, key, pages): Pages / Quick Look picker (app-wide) | FilePreview.swift › `DocumentReader.paged` | drawing only (`documents.quickLook`) | tested (kept for every paged file) |
| V-14 | Paged, "Pages": 0.3 s wait, "Making the pages…", LibreOffice rendition shown as PDF with page/slide reported (unit) | FilePreview.swift › `paged` | `model.render(file)`; `model.viewing = .page(..., unit:)` | part · tested ("Making the pages…" compiled); the pages through `file pictures`, which asks LibreOffice through `file render`; the page in view is told to the assistant |
| V-15 | Paged, rendition failed: orange problem text and Quick Look instead | FilePreview.swift › `paged` | `model.viewing = .unknown` | tested (why, in the warning colour, and "Open") |
| V-16 | Paged, "Quick Look" chosen | FilePreview.swift › `paged` | `model.viewing = .unknown` | tested; "Quick Look" opens the file in the system's program, as decided (OTH-099) |
| V-17a | Excel workbooks (xlsx, xls, numbers…): Quick Look preview, a new view per file and version | FilePreview.swift › `FilePreview`, `quickLookView` | `model.viewing = .unknown` | compiled (opened in the system's program, as decided: OTH-099) |
| V-17b | Pictures (png, jpg, heic…): Quick Look preview | FilePreview.swift › `FilePreview` | `model.viewing = .unknown` | part · compiled (png and the kinds GPUI draws) |
| V-17c | Any other non-text file (not text per the CLI's `text` flag, not PDF, not paged): Quick Look shows what the Mac can, else its generic file icon; nothing is converted | FilePreview.swift › `FilePreview` | `model.viewing = .unknown` | part · compiled (an Open button) |
| V-18 | Leaving the viewer clears what the assistant is told | FilePreview.swift › `.onDisappear` | `model.viewing = nil` | tested |
| V-19 | Assistant chat answers and notes use the same Markdown drawing (not lazy) | RichText.swift › `MarkdownView(text:)` | drawing only | tested (the assistant's answers are drawn as the notes are) |

## 7 Sheets and dialogs

`SheetFrame` (Sheets.swift) = title, content, spinner while acting, "Cancel" (Escape) and the action button (Return; disabled while acting; closes on success).

| # | Screen or action | Swift source | Model call | GPUI app |
|---|---|---|---|---|
| D-01 | Confirm "Move “<node>” to the trash?" (message counts nodes under it): "Move to Trash" (destructive, Return) | WorktreeApp.swift › `RootView.confirmationDialog(pendingRemoval)` | `model.remove(item)` | seen, tested (Return) |
| D-02 | … "Cancel" (Escape) | WorktreeApp.swift › same | `model.pendingRemoval = nil` | seen, tested (Escape) |
| D-03 | Confirm trash of documents / attachments / a saved email (title and message by `TrashRequest`): "Move to Trash" (Return) | WorktreeApp.swift › `confirmationDialog(pendingTrash)`; AppModel.swift › `TrashRequest` | `model.trash(request)` | tested (a document; Return) |
| D-04 | … "Cancel" (Escape) | WorktreeApp.swift › same | `model.pendingTrash = nil` | tested (Escape) |
| D-05 | Alert "Worktree" (any error): "OK" (Return) | WorktreeApp.swift › `.alert(errorMessage)` | `model.errorMessage = nil` | tested (Return; Dismiss as a button); a line under the toolbar, as decided (OTH-099) |
| D-06 | Synced root alert (S-09/S-10) and synced collections alert (S-11/S-12) — Cancel has role cancel only | WorktreeApp.swift | see section 3 | tested (Escape and Return, as every question) |
| D-07 | Sheet `.newNode(parent:)` "New node in “X”" / "New project collection": Title, Kind, Status; "Create" (Return) / Cancel | Sheets.swift › `NewNodeSheet` | `model.addNode(parent:title:kind:status:)` | tested (Title, Kind, Status; "Create", off with no title; Return, Escape) |
| D-08 | Sheet `.rename(item)`: Title (prefilled); "Rename" (enabled when changed) | Sheets.swift › `RenameSheet` | `model.rename(item, to:)` | seen, tested (off while the title is the same; Return then does nothing; the name is selected) |
| D-09 | Sheet `.move(item)`: "To the top level, as a project collection" toggle; node picker (filter; excludes itself and below); "Move" | Sheets.swift › `MoveSheet`, `NodePicker` | `model.move(item, under:)` | tested ("To the top level, as a project collection" as a switch, the list set aside; the picker leaves out the node and what is inside it; "Move") |
| D-10 | Sheet `.note(edit)` "Note on “X”": text editor; "Save" / "Remove Note" (when emptied) | Sheets.swift › `NoteSheet` | `model.annotate(edit, text:)` | tested (several lines, kept with ⌘Return; "Remove Note" when emptied; off while unchanged) |
| D-11 | Sheet `.addReference`: see R-06 | Sheets.swift › `AddReferenceSheet` | `model.addReference(to:note:)` | tested |
| D-12 | Confirm (Files) "Move “X” to the trash?" / "Move n files and folders…": "Move to Trash" (Return), "Cancel" (Escape) | FilesTab.swift › `confirmationDialog(removing)` | `model.remove(files)` | tested (one file and two; Return, Escape) |
| D-13 | Alert (Files) "Rename “X”" with Name field: "Rename" / "Cancel" — no explicit Return/Escape shortcuts | FilesTab.swift › `.alert(renaming)` | `model.rename(file, to:)` | tested (Return, Escape) |
| D-14 | Alert (Files) "New Folder" with Name: "Create" / "Cancel" — no explicit Return/Escape shortcuts | FilesTab.swift › `.alert(newFolderIn)` | `model.makeFolder(path)` | tested (Return, Escape) |
| D-15 | Alert (Documents) "Rename “X”" (extension stays): "Rename" (Return) / "Cancel" (Escape) | NodeDetailView.swift › `DocumentsTab.alert(renaming)` | `model.rename(document, to:)` | seen, tested (Return) |
| D-16 | Alert (Documents) "New Folder" / "New Folder in “X”": "Create" (Return) / "Cancel" (Escape) | NodeDetailView.swift › `alert(addingFolderIn)` | `model.addDocumentFolder(in:path:)` | tested (Return) |
| D-17 | Alert (Documents) "Rename “<folder>”": "Rename" (Return) / "Cancel" (Escape) | NodeDetailView.swift › `alert(renamingFolder)` | `model.renameDocumentFolder(_:to:)` | tested (Return) |
| D-18 | Confirm (Documents) "Remove the folder “X”?": "Remove Folder" (Return) / "Cancel" (Escape) | NodeDetailView.swift › `confirmationDialog(removingFolder)` | `model.removeDocumentFolder(_:)` | tested (Return, Escape) |
| D-19 | Alert (Documents) "New Word Document / Excel Workbook / PowerPoint Presentation" with Name: "Create" (Return) / "Cancel" (Escape) | NodeDetailView.swift › `alert(creating)` | `model.newDocument(in:name:)` | tested (Word, Excel, PowerPoint; Return, Escape) |
| D-20 | Sheet `.cleanDisclaimers(emails, scope)`: title by scope / one email / n emails; loads on open | DisclaimerSheet.swift › `DisclaimerSheet.load` | `model.findDisclaimers(emails)` | tested (the node's title; found before the sheet is shown, and a notice when nothing is found); compiled (one email, n emails) |
| D-21 | Disclaimers: "By Disclaimer" / "By Email" picker (several emails; By Disclaimer by default for a node or >5 emails) | DisclaimerSheet.swift › `header` | drawing only | tested (By Disclaimer for a node's emails); compiled (more than five) |
| D-22 | Disclaimers by email: each part highlighted with a Remove/Keep checkbox | DisclaimerSheet.swift › `EmailReview.partView` | drawing only | tested |
| D-23 | Disclaimers by email: folded text "⋯ n more lines" and "Show in full" | DisclaimerSheet.swift › `EmailReview.plainText` | drawing only | tested |
| D-24 | Disclaimers by disclaimer: group checkbox (all / none / mixed) | DisclaimerSheet.swift › `GroupReview` | drawing only | tested (all, none); compiled (some) |
| D-25 | … "Show all n lines" / "Show less" | DisclaimerSheet.swift › `GroupReview` | drawing only | tested |
| D-26 | … "Show its n emails" / "Hide its emails", with one checkbox per email | DisclaimerSheet.swift › `GroupReview` | drawing only | tested |
| D-27 | Disclaimers footer: "Select All" | DisclaimerSheet.swift › `footer` | drawing only | tested |
| D-28 | … "Select None" | DisclaimerSheet.swift › `footer` | drawing only | tested |
| D-29 | … counter "n of m parts in k emails" | DisclaimerSheet.swift › `footer` | drawing only | tested |
| D-30 | … "Cancel" (Escape) | DisclaimerSheet.swift › `footer` | drawing only | tested |
| D-31 | … "Remove n Parts" (Return) | DisclaimerSheet.swift › `accept` | `model.removeDisclaimers(cuts)` | tested (with nothing ticked Return removes nothing) |
| D-32 | Sheet `.mailFolder(.new)` "New Folder": Name (clash and "/" errors); "Create" / "Create and Move" | MailFolders.swift › `MailFolderSheet` | `model.addMailFolder(_:emails:files:)` | tested (a name with "/" and a taken name are refused and the sheet stays; "Create", "Create and Move") |
| D-33 | Sheet `.mailFolder(.rename)`: "Rename" | MailFolders.swift › `MailFolderSheet` | `model.renameMailFolder(_:to:)` | tested (the name is there to change) |
| D-34 | Sheet `.mailFolder(.remove)` "Remove the Folder “X”?": "Remove" | MailFolders.swift › `MailFolderSheet` | `model.removeMailFolder(_:)` | tested (Return) |
| D-35 | Gather sheet "Move n of m email(s) into “F”?" with progress line | Sheets.swift › `GatherSheet` | drawing only (`model.gathering`) | seen, tested (the title follows the ticks; the progress line compiled) |
| D-36 | Gather: "Select All" | Sheets.swift › `GatherSheet` | drawing only | tested |
| D-37 | Gather: "Select None" | Sheets.swift › `GatherSheet` | drawing only | tested |
| D-38 | Gather: list sections Can move (selectable) / In Deleted Items / No longer in the mailbox (not selectable) | Sheets.swift › `GatherSheet` | drawing only | part · tested (what can move, ticked row by row); compiled (the two sections that cannot) |
| D-39 | Gather: "Move All" / "Move n" (Return); Cancel (Escape) | Sheets.swift › `GatherSheet` | `model.gatherMail(only:)` | tested ("Move All" / "Move n", Return; with none ticked nothing moves; Escape) |
| D-40 | Collect sheet "Save n email(s) from “F” into the node?": list with invitation/attachment marks, progress line | Sheets.swift › `CollectSheet` | drawing only | tested (the list with its marks as words; the progress line compiled) |
| D-41 | Collect: "Save" (Return; disabled while gathering) | Sheets.swift › `CollectSheet` | `model.collectMail(confirm: true)` | tested (Return) |
| D-42 | Collect: Cancel (Escape) | Sheets.swift › `SheetFrame` | drawing only | tested |
| D-43 | (Gather and collect plans are asked from the mail menu, H-12, H-13) | NodeDetailView.swift › `mailPart` | `model.gatherPlan()`, `model.collectMail(confirm: false)` | tested |
| D-44 | Alert "Nothing new in “F”": "OK" (Return), "Cancel" (Escape) | NodeDetailView.swift › header `.alert(collectNote)` | drawing only | tested (Return and Escape close it) |
| D-45 | Alert "All n email(s) found are in “F” already" (lists Deleted Items / no longer in mailbox): "OK" (Return), "Cancel" (Escape) | NodeDetailView.swift › header `.alert(gatherNote)` | drawing only | tested (Return closes it; the two lists compiled) |
| D-46 | Mailbox folder sheet: filter field (Return picks the only match), folder tree/list with counts, loading / error | Sheets.swift › `MailboxFolderSheet` | `model.mailboxFolders()` | part · seen, tested (filter, Return picks the only match, the list as a tree or by path, reading, the reading error); counts only compiled |
| D-47 | … double-click or Return on a folder chooses it at once | Sheets.swift › `MailboxFolderSheet` (`contextMenu primaryAction`) | `model.setMailboxFolder(path, node:)` | tested (Return on the chosen one); compiled (a double click chooses it) |
| D-48 | … "Choose" (Return) | Sheets.swift › `MailboxFolderSheet` | `model.setMailboxFolder(path, node:)` | tested |
| D-49 | … "Clear" (when one is set: "Now: …") | Sheets.swift › `MailboxFolderSheet` | `model.setMailboxFolder(nil, node:)` | tested |
| D-50 | … save error shown in red; Cancel (Escape) | Sheets.swift › `MailboxFolderSheet` | drawing only | part · tested (Escape); the refusal's line only compiled |
| D-51 | Sheet `.mailDocuments(chosen:)` "Send documents by email": checkbox per document, To field (commas/semicolons/newlines), Subject; "Create Email" (Return) | Sheets.swift › `MailDocumentsSheet` | `model.mailDocuments(_:to:subject:)` | seen, tested (ticks, To split at commas and semicolons, Subject, Return; nothing ticked does nothing; against the stand-in mail command) |
| D-52 | Sheet `.attachmentReview` "Move n older attachment(s) to History?": groups under "Current: <name>" (click opens it) | Sheets.swift › `AttachmentReviewSheet` | `model.openFile` | part · seen, tested (the groups); a click that opens the file only compiled |
| D-53 | Review: "Tick All" | Sheets.swift › `AttachmentReviewSheet` | drawing only | tested |
| D-54 | Review: "Tick None" | Sheets.swift › `AttachmentReviewSheet` | drawing only | tested |
| D-55 | Review row: checkbox (strong proposals pre-ticked), name (click opens), why, size, date | Sheets.swift › `AttachmentReviewSheet.row` | `model.openFile` | part · seen, tested (tick, name, why, size, date; strong ones ticked); opening only compiled |
| D-56 | Review: "Do not propose the ones I leave unticked again" toggle | Sheets.swift › `AttachmentReviewSheet` | drawing only | tested |
| D-57 | Review: "Move to History" / "Done" (Return) | Sheets.swift › `AttachmentReviewSheet` | `model.settleReview(archive:keep:)` | seen, tested |
| D-58 | Sheet `.linkMeeting`: see M-18…M-23 | Sheets.swift › `LinkMeetingSheet` | `model.linkMeetings` | seen, tested (see M-18…M-23) |
| D-59 | Sheet `.adopt` / `.adoptUnder(scope)`: see S-13…S-25 | AdoptSheet.swift | `model.applyFolders` | seen, tested (see S-13…S-25) |
| D-60 | Sheet `.updated(answer)`: see S-26…S-28 | Sheets.swift › `UpdatedSheet` | — | tested (see S-26…S-28: what changed, "nothing changed", Done) |
| D-61 | Sheet `.projectSettings(item)` "Project Settings" / "Project Collection Settings": path, prompts editor (see ST-35…ST-40), "Application Settings…" link | PromptsView.swift › `ProjectSettingsSheet` | drawing only | seen, tested (the folder, the prompts editor, the link to the application's settings) |
| D-62 | … "Done" (Return); a hidden "Close" button takes Escape | PromptsView.swift › `ProjectSettingsSheet` | drawing only | tested ("Done", Return and Escape; both are first the editor's when its form or question is open); seen (Escape straight after opening closes the sheet; Escape on the form leaves the sheet) |
| D-63 | Confirm (Meetings) "Move the recording into this node’s folder?": "Move" (Return) / "Cancel" (Escape) | NodeDetailView.swift › `MeetingsTab.confirmationDialog` | `model.moveRecording(_, back: false)` | tested (Return moves it, Escape leaves it) |
| D-64 | Confirm (Workstreams) "Move the n earlier version(s) of “X” to History?": "Move n File(s) to History" (Return) / "Cancel" (Escape) | NodeDetailView.swift › `WorkstreamsTab.confirmationDialog` | `model.archiveAttachments(_, true)` | tested (the system's alert: Escape, the yes; it answers the keyboard whatever holds it) |
| D-65 | Confirm (Assistant history) "Delete this conversation?": "Delete" (destructive, Return) / "Cancel" (Escape) | AssistantView.swift › `historyList.confirmationDialog` | `assistant.forget(_)` | tested (Escape); compiled ("Delete", Return) |
| D-66 | Sheet (assistant) "Move this conversation to another node": "The whole tree" toggle, node picker; "Move" (Return) / Cancel | AssistantView.swift › `MoveConversationSheet` | `assistant.transfer(to:)` | tested ("Move", Return); compiled ("The whole tree", Cancel) |
| D-67 | Confirm (Prompts) "Remove the prompt “X”?": "Remove" (Return) / "Cancel" (Escape) | PromptsView.swift › `PromptsEditor.confirmationDialog` | `model.changePrompts(["remove"], …)` | seen, tested (in the page: Return removes, Escape keeps) |
| D-68 | Sheet (Prompts) "New prompt" / "Change the prompt": Title, Name, shown-in toggles (app / collection level), Text; "Save" (Return), error line | PromptsView.swift › `PromptEditSheet` | `model.changePrompts(["add"/"update"], …, input:)` | seen, tested (in the page: Return in a one-line field and ⌘Return save, Escape gives up; the two "shown in" switches; the error line) |
| D-69 | Confirm (Tools) "Start the assistant again?": "Save and Start Again" (Return) / "Cancel" (Escape) | ToolsView.swift › `ToolSettings.confirmationDialog` | `model.switchTools(disable:enable:)` | part · tested (the question's keys, put up by the test: Return saves, Escape does not, switching back takes it away); compiled (that "Save" puts it up when answers are being written) |
| D-70 | Alert (Settings General) "This folder is synced by X": "Use It Anyway" (Return) / "Cancel" (role cancel) | SettingsView.swift › `GeneralSettings.alert(syncedRoot)` | `AppConfig.store`, `model.settingsChanged()` | tested (in the page, not a dialog: Return, Escape) |
| D-71 | Open panel "Use This Folder" (tree folder) | AppModel.swift › `chooseRoot()` | `model.useRoot` / `pendingRoot` | tested (the system's panel answered by the test: one folder, "Use This Folder"); its drawing is the system's |
| D-72 | Open panel "Add to Tree" (several folders, from home, 980×620) | AppModel.swift › `chooseTopFolders()` | `model.offerTopFolders` | tested (the system's panel answered by the test: several folders); its drawing is the system's |
| D-73 | Save panel (narrative export, .html) | StoryTab.swift › `export()` | `model.exportStory` | tested (the system's save panel answered by the test: the file written there, then shown in the Finder); its drawing is the system's |
| D-74 | Open panel "Use" (Settings path rows: folder / file / app) | SettingsView.swift › `choose(_:)` | `AppConfig.store` | tested (what is chosen is saved as if typed; "Choose…" only on folders and programs, by the setting's name); compiled (the panel) |

## 8 Assistant

| # | Screen or action | Swift source | Model call | GPUI app |
|---|---|---|---|---|
| AS-01 | Placement: hidden / panel (inspector column on the right of the main window, 320–700, ideal 380) / own window | WorktreeApp.swift › `RootView.inspector`; AppModel.swift › `AssistantPlacement` | `model.assistantPlacement` | tested (hidden / side panel, 380 wide / own window); the panel's width is fixed |
| AS-02 | Showing the assistant in a window takes it from the window it was in (one assistant for the app) | WorktreeApp.swift › `RootView.onChange(assistantPlacement)` | `Desk.giveAssistant(to:)` / `Desk.assistantHidden(in:)` | compiled (the desk gives the assistant to the window that shows it; one window in the tests) |
| AS-03 | Panel header in the title bar: node title + path ("The whole tree" / "No node is open") | AssistantView.swift › `titleBlock` | drawing only | tested (title and path, in the pane's first line) |
| AS-04 | Header: Activity / Conversation switch button (shows activity count) | AssistantView.swift › `headerButtons` | drawing only (`assistant.tab`) | tested (with the count of steps) |
| AS-05 | Header: Tasks button (count; orange warning icon when one waits or may be stuck) → popover | AssistantView.swift › `headerButtons` | `model.showAssistantTasks` | seen, tested (a popover: count; ⚠ when one waits or may be stuck compiled) |
| AS-06 | Header: Earlier conversations (clock) → popover (disabled unless ready) | AssistantView.swift › `headerButtons` | `model.showAssistantHistory` | tested (a popover; disabled unless ready compiled) |
| AS-07 | Header: New conversation (disabled unless ready and not running) | AssistantView.swift › `headerButtons` | `assistant.newConversation()` | tested |
| AS-08 | Panel "…" menu ▸ Model: <name> ▸ <provider> ▸ <model> (checkmark on the current) | AssistantView.swift › `modelChoices` | `assistant.choose(provider:model:)` | compiled (a submenu per provider, its models in it, the one in use checked; only providers set up) |
| AS-09 | … Model ▸ Providers and Keys… (opens Settings) | AssistantView.swift › `modelChoices` | drawing only (`SettingsLink`) | tested (the same item: Settings opens) |
| AS-10 | Panel "…" ▸ Move This Conversation to Another Node… | AssistantView.swift › `headerButtons` | sheet D-66 | tested (through the window's button; the panel's "…" item is the same act) |
| AS-11 | Panel "…" ▸ Open the Assistant in Its Own Window | AssistantView.swift › `headerButtons` | `model.assistantPlacement = .window` | tested (the "…" item's action) |
| AS-12 | Window header: model menu (current model name) | AssistantView.swift › `modelMenu` | `assistant.choose(provider:model:)`; `assistant.loadCatalog()` on appear | tested (the name) |
| AS-13 | Window header: Move conversation (arrow) | AssistantView.swift › `headerButtons` | sheet D-66 | tested |
| AS-14 | Window header: Pin (keeps the window floating in front while the app is active; remembered) | AssistantView.swift › `headerButtons`; SplitMemory.swift › `WindowPin` | drawing only (`assistant.window.pinned`) | seen (pinned, the window stays in front of the main one and takes the keyboard when clicked), tested (remembered) |
| AS-15 | Window header: Put back in the main window | AssistantView.swift › `headerButtons` | `model.assistantPlacement = .panel` | tested |
| AS-16 | States: "Starting the assistant…"; "Choose a model" with "Open Settings…"; "The assistant is not running" with problem and "Try Again" | AssistantView.swift › `chatBody` | `assistant.restart()` | seen ("Choose a model" with the reason and "Open Settings…"), tested ("Starting the assistant…"); compiled ("not running" with "Try Again") |
| AS-17 | Conversation: user bubbles (right), assistant answers as Markdown, notices (orange); time stamp and, for questions, the node's status then | AssistantView.swift › `conversation`, `bubble`, `stamp` | drawing only | tested (the question on the right and the answer, time and node status beneath); compiled (notices in the warning colour; the answers drawn as Markdown by the kit's view, safe for untrusted text) |
| AS-18 | Streaming answer bubble; activity line with spinner ("Thinking…", "Reading an email…") | AssistantView.swift › `conversation` | drawing only | tested (the streaming answer; the activity line with a spinner) |
| AS-19 | "Nothing came from the assistant for X: it may be stuck" with "Stop" | AssistantView.swift › `conversation` | `assistant.stopAnswer()` | compiled |
| AS-20 | Empty conversation: sentence + one button per offered prompt (asks it at once) | AssistantView.swift › `suggestions` | `assistant.ask(prompt.text)` | tested (the sentence, the built-in starts offered) |
| AS-21 | Prompts could not be read: orange note | AssistantView.swift › `suggestions` | drawing only | compiled |
| AS-22 | Prompts menu (beside the input) ▸ <prompt title> (asks at once) | AssistantView.swift › `presetMenu` | `assistant.ask(prompt.text)` | tested (the menu's item asks at once) |
| AS-23 | Prompts menu ▸ Prompts of This Project… / Prompts of This Project Collection… | AssistantView.swift › `presetMenu` | `model.sheet = .projectSettings(focus)` | tested (Prompts of This Project…: the project's settings sheet) |
| AS-24 | Prompts menu ▸ Prompts of the Application… (opens Settings) | AssistantView.swift › `presetMenu` | drawing only (`SettingsLink`) | tested (Settings opens) |
| AS-25 | Input editor: grows with the text to 320 pt then scrolls; placeholder; takes focus when it appears | PromptEditor.swift › `PromptEditor`, `PromptTextView` | drawing only | part · tested (takes the text and grows from one to 14 lines); compiled (focus when it appears) |
| AS-26 | Input: Return sends (not while composing marked text) | PromptEditor.swift › `doCommandBy insertNewline` | `assistant.send()` | tested |
| AS-27 | Input: ⇧Return / ⌥Return insert a new line | PromptEditor.swift › `doCommandBy` | drawing only | compiled (the field's own ⇧↩) |
| AS-28 | Input: ↑ on the first line walks to earlier sent prompts | PromptEditor.swift › `doCommandBy moveUp` | `assistant.history.previous(current:)` | tested |
| AS-29 | Input: ↓ on the last line walks to later ones | PromptEditor.swift › `doCommandBy moveDown` | `assistant.history.next()` | tested |
| AS-30 | Input: all AppKit text keys (word moves, line ends, undo, Emacs keys); no smart quotes/dashes/replacements | PromptEditor.swift › `makeNSView` | drawing only | part · compiled (the field's own text keys) |
| AS-31 | Send button (disabled when empty) | AssistantView.swift › `input` | `assistant.send()` | tested (nothing is sent while nothing is written) |
| AS-32 | Stop button (replaces Send while running) | AssistantView.swift › `input` | `assistant.stopAnswer()` | tested |
| AS-33 | Approval card "The assistant wants to make a change": summary (scrolls, max 220) | AssistantView.swift › `confirmCard` | drawing only | tested (scrolls past 220) |
| AS-34 | … "Deny" (Escape) | AssistantView.swift › `confirmCard` | `assistant.answer(c, "deny")` | tested (Escape in the input or in the pane); as decided (OTH-099) |
| AS-35 | … "Allow All" (also the other changes of this request) | AssistantView.swift › `confirmCard` | `assistant.answer(c, "allow_all")` | tested (offered) |
| AS-36 | … "Allow" (Return) | AssistantView.swift › `confirmCard` | `assistant.answer(c, "allow")` | tested (⌘Return in the input, Return in the pane; a plain Return in the input never approves); as decided (OTH-099) |
| AS-37a | Send-once card "The assistant wants to send an email" (paperplane), the draft in full; no Allow All | AssistantView.swift › `confirmCard` (`once`) | drawing only | tested (no "Allow All") |
| AS-37b | … "Send" (Return) | AssistantView.swift › `confirmCard` | `assistant.answer(c, "allow")` | tested (the button "Send") |
| AS-37c | … "Deny" (Escape) | AssistantView.swift › `confirmCard` | `assistant.answer(c, "deny")` | tested |
| AS-38a | Web card "The assistant wants to go out to the web" (globe) + "What is shown below leaves this Mac…" | AssistantView.swift › `confirmCard` (`web`) | drawing only | part · tested (title); compiled (the sentence) |
| AS-38b | … "Allow for This Conversation" | AssistantView.swift › `confirmCard` | `assistant.answer(c, "allow_all")` | tested |
| AS-38c | … "Allow" (Return) | AssistantView.swift › `confirmCard` | `assistant.answer(c, "allow")` | tested |
| AS-38d | … "Deny" (Escape) | AssistantView.swift › `confirmCard` | `assistant.answer(c, "deny")` | tested |
| AS-39 | The approval card also shows on the Activity tab | AssistantView.swift › `body` | drawing only | tested (the card is under either tab) |
| AS-40 | Tasks popover: "Tasks in progress (n)" / "No task is in progress" + explanation | TasksView.swift › `TasksList` | drawing only | tested ("No task is in progress"); compiled ("Tasks in progress (n)", the explanation) |
| AS-41 | Task row: health mark (working spinner / waiting hand / quiet warning), title, "on screen", place, question, state line ("For 3 min · …") | TasksView.swift › `TasksList.row`, `state`, `TaskMark` | drawing only | tested (title, "on screen", the question); compiled (the mark, the state line) |
| AS-42 | Task row click: closes the popover and shows that node and its conversation | TasksView.swift › `TasksList.row` | `model.assistantMoved(to: talk.nodeID)` | tested |
| AS-43 | Task row "Stop" | TasksView.swift › `TasksList.row` | `assistant.stop(talk)` | tested |
| AS-44 | Earlier conversations popover: "None yet…" or rows (title, started, n questions) | AssistantView.swift › `historyList` | drawing only | tested (a row: title, n questions); compiled ("None yet…") |
| AS-45 | … row "Open" (resume; disabled while running; the open one goes into the list) | AssistantView.swift › `historyList` | `assistant.resume(conversation)` | tested |
| AS-46 | … row trash (asks, D-65) | AssistantView.swift › `historyList` | `assistant.forget(conversation)` | tested (asks; Escape deletes nothing) |
| AS-47 | Transfer the conversation to another node or the whole tree (D-66); afterwards the window selects that node | AssistantView.swift › `MoveConversationSheet`; Desk.swift › `onTransferred` | `assistant.transfer(to:)`, `model.assistantMoved(to:)` | tested (a node chosen, Return; sent to the program); compiled (the whole tree, the window selecting the node) |
| AS-48 | Activity tab: "CLI commands" checkbox (remembered) | ActivityView.swift › `ActivityView` | drawing only (`assistant.activity.cli`) | tested |
| AS-49 | Activity: "Follow" checkbox (keep newest in view; remembered) | ActivityView.swift › `ActivityView` | drawing only (`assistant.activity.follow`) | tested |
| AS-50 | Activity: "Copy" (whole shown log as text) | ActivityView.swift › `ActivityView` | drawing only (pasteboard) | tested |
| AS-51 | Activity: "Clear" (the entries of the conversation on screen) | ActivityView.swift › `ActivityView` | `assistant.activityLog.removeAll` | tested |
| AS-52 | Activity row: time, icon/colour by kind (question, tool start/end, cli, approval asked/given, refused, extract, usage, error, run end), label, duration; chevron or double-click shows details | ActivityView.swift › `row`, `symbol`, `color` | drawing only | tested (the line, its details by the chevron and by a double click); compiled (time, an icon and a colour by kind, duration) |
| AS-53 | Activity: empty "Nothing yet" | ActivityView.swift › `ActivityView` | drawing only | tested |
| AS-54 | Node row in the Project Explorer shows the task mark of a running task (PE-04) | SidebarView.swift › `NodeRow` | `assistant.task(inNode:)` | tested (see PE-04) |
| AS-55 | Assistant follows the selected node (conversation per node; "tree" when none) | WorktreeApp.swift › `.onChange(selection)`; AssistantView.swift › `onAppear` | `assistant.setFocus(_)` | tested (the conversation of the node chosen is opened) |
| AS-56 | Assistant asks for windows on nodes (`open_windows`) | Desk.swift › `want`, `takeWanted` | see W-09 | tested (a second main window opens) |

## 9 Settings window

| # | Screen or action | Swift source | Model call | GPUI app |
|---|---|---|---|---|
| ST-01 | Tabs General / Models / Hot Keys / Prompts / Tools; 820×600 | SettingsView.swift › `SettingsView` | `Desk.settings.start()` | seen, tested (five pages, all built) |
| ST-02 | General: red problem line; note when launch flags override (`--root` etc.) | SettingsView.swift › `GeneralSettings` | drawing only (`model.launchOverrides`) | part · tested (the red line); compiled (the note on launch flags) |
| ST-03 | General path row (each): status icon (not set / found / nothing at this path), title, text field (Return saves), "Choose…" (not for text kinds), help line | SettingsView.swift › `row`, `choose`, `save`, `write` | `AppConfig.store`, `model.settingsChanged()` | seen, tested (name, set or not and from where, a field that Return saves, Save, Unset, "Choose…" for a folder, a program or an application as in the Swift app: BUG-071; the state as an icon: not set, set, found, a problem) |
| ST-04 | Your tree ▸ Tree folder (`WORKTREE_ROOT`; synced folder asks, D-70) | SettingsView.swift › `root` | as ST-03 | part · tested (a synced folder asks: Return, Escape) |
| ST-05 | Meetings and email ▸ Meetings folder | SettingsView.swift › `meetings` | as ST-03 | seen, tested (its row, the same row as every setting's) |
| ST-06 | … untype studio command | SettingsView.swift › `studio` | as ST-03 | seen, tested (its row, the same row as every setting's) |
| ST-07 | … m365mail command | SettingsView.swift › `mail` | as ST-03 | seen, tested (its row, the same row as every setting's) |
| ST-08 | The web ▸ Tavily key: secure field (never shown), set/not-set icon, Return or "Save" | SettingsView.swift › `GeneralSettings` "The web" | `AppConfig.store`, `model.settingsChanged()` | seen, tested (a masked field: dots; never read back; Save) |
| ST-09 | Claude Code ▸ "Open Claude Code in" picker: Not set / cmux / Ghostty / herdr (saves on change) | SettingsView.swift › `terminal` | as ST-03 | seen, tested (Not set / cmux / Ghostty / herdr as buttons, the one in use marked; saved when chosen, "Not set" takes it away) |
| ST-10 | … Claude Code command (text) | SettingsView.swift › `claude` | as ST-03 | tested (its row, the same row as every setting's) |
| ST-11 | … Claude Code model (text) | SettingsView.swift › `claudeModel` | as ST-03 | tested |
| ST-12 | … cmux command | SettingsView.swift › `cmux` | as ST-03 | tested (its row, the same row as every setting's) |
| ST-13 | … Ghostty app | SettingsView.swift › `ghostty` | as ST-03 | tested (its row, the same row as every setting's) |
| ST-14 | … herdr command | SettingsView.swift › `herdr` | as ST-03 | tested (its row, the same row as every setting's) |
| ST-15 | … "Check the Mailbox Sign-In" (runs `m365mail auth status`; "Signed in as …" / "Not signed in…") | SettingsView.swift › `checkMail` | drawing only (runs the process itself) | part · seen, tested ("Check the Settings" checks all of them, the mailbox's sign-in among them; only on its button) |
| ST-16 | Programs ▸ Node.js; "Found on this Mac:" links set it | SettingsView.swift › `node`, `AppConfig.nodeCandidates` | as ST-03 | part · compiled (no "Found on this Mac") |
| ST-17 | Programs ▸ Worktree CLI | SettingsView.swift › `cli` | as ST-03 | tested (its row, the same row as every setting's) |
| ST-18 | Programs ▸ Assistant; "Beside the CLI:" link sets it | SettingsView.swift › `agent`, `AppConfig.agentBeside` | as ST-03 | part · compiled (no "Beside the CLI") |
| ST-19 | Models: "Set the programs first" when not configurable | SettingsView.swift › `ModelSettings` | drawing only | part · tested (the tool's own words when the assistant's program is not set, and where it is set; not the Swift's sentence) |
| ST-20 | Models: provider list in sections Standard / More providers / Set up outside the app; status dot (problem / set up / not), checkmark on the one in use | SettingsView.swift › `ModelSettings.section` | drawing only | part · seen, tested (the three sections, a dot by state, a mark on the one in use); compiled (no keyboard movement in the list) |
| ST-21 | Models: loading ("Asking the assistant for its providers…"); "could not be listed" with "Try Again" | SettingsView.swift › `ModelSettings` | `assistant.loadCatalog()`, `assistant.settingsChanged()` | part · tested ("could not be listed" with "Try Again"); compiled (the line while asking) |
| ST-22 | Provider: fields from the catalog (secure fields with eye show/hide), key name and "taken from the environment" note | SettingsView.swift › `ProviderSettings.fieldRow` | drawing only | seen, tested (fields from the catalog, the variable's name, a secret as dots with an eye beside it); no "taken from the environment": a value that is kept is never read back |
| ST-23 | Provider: "Revert" | SettingsView.swift › `ProviderSettings` | drawing only | compiled (empties the fields) |
| ST-24 | Provider: "Save" (Return) | SettingsView.swift › `ProviderSettings.save` | `AppConfig.store`, `assistant.settingsChanged()` | seen, tested (the button and Return in a field; an empty field is left as it is kept) |
| ST-25 | Provider Model section: problem with "Ask Again" | SettingsView.swift › `ProviderSettings` | `assistant.settingsChanged()` | part · seen (the problem and "Ask Again"); compiled (the button) |
| ST-26 | … filter field (more than 20 models), Model picker | SettingsView.swift › `ProviderSettings` | drawing only | part · seen, tested (a list to pick from, not a picker); compiled (the filter past 20 models) |
| ST-27 | … "Try It" (one word from the model; result with ms) | SettingsView.swift › `test` | `assistant.test(provider:model:)` | seen, tested (a good answer and a refusal, with ms) |
| ST-28 | … "Use for the Assistant" / "The assistant uses this model" | SettingsView.swift › `ProviderSettings` | `assistant.choose(provider:model:)` | seen, tested |
| ST-29 | Hot Keys: find field (operation or key) with clear | ShortcutsView.swift › `ShortcutSettings` | drawing only | seen (the field and its clear button) |
| ST-30 | Hot Keys: one row per `ShortcutAction` grouped by `ShortcutGroup`; key button → "Press keys…" recorder (Esc alone cancels; refuses clashes with a red message) | ShortcutsView.swift › `row`, `startRecording` | `Shortcuts.set(_:_:)` | seen, tested (a recorder: Escape alone gives up, a clash or no ⌘/⌃ is refused in red) |
| ST-31 | Hot Keys row: clear (x) the key | ShortcutsView.swift › `clear` | `Shortcuts.set(_, nil)` | seen, tested (the menu item loses its key too) |
| ST-32 | Hot Keys row: back to default | ShortcutsView.swift › `restore(action)` | `Shortcuts.reset([action])` | seen, tested |
| ST-33 | Hot Keys: "Fixed keys" section (read-only) | ShortcutsView.swift › `FixedShortcut.all` | drawing only | compiled |
| ST-34 | Hot Keys: "Restore All Defaults" | ShortcutsView.swift › `restore(nil)` | `Shortcuts.reset(nil)` | tested |
| ST-35 | Prompts (application level): "New Prompt…" | PromptsView.swift › `PromptsEditor` | sheet D-68 | seen, tested |
| ST-36 | Prompts: section "Of the application" rows with "Edit…" | PromptsView.swift › `PromptsEditor` | sheet D-68 | seen, tested |
| ST-37 | … "Remove…" (asks, D-67) | PromptsView.swift › `PromptsEditor` | `model.changePrompts(["remove"], …)` | seen, tested (asks in the page) |
| ST-38 | Prompts: section "Built-in" / "From above": "In use" switch, or "replaced by a prompt of the same name", or "off at …" | PromptsView.swift › `PromptsEditor` | `model.changePrompts(["on"/"off"], …)` | part · seen, tested ("In use" / "Off" as a button, on and off); compiled ("replaced", "off at") |
| ST-39 | Prompts row text: title, name, source / where shown, text preview | PromptsView.swift › `description`, `places` | drawing only | seen, tested (the first line of the text) |
| ST-40 | The same editor in Project / Project Collection Settings (D-61) | PromptsView.swift › `ProjectSettingsSheet` | `model.prompts(of:)`, `model.changePrompts` | seen, tested (in the settings sheet of a project and of a project collection) |
| ST-41 | Tools: loading / "could not be listed" with "Try Again" | ToolsView.swift › `ToolSettings` | `model.assistantTools()` | part · tested ("could not be listed" with "Try Again"); compiled (the line while asking) |
| ST-42 | Tools: explanation, search field, "n of m on", unknown-names note, error | ToolsView.swift › `header` | drawing only | part · seen, tested (explanation, search, "n of m on"); compiled (the note on unknown names) |
| ST-43 | Tools: group header "All On" / "All Off" | ToolsView.swift › `tools` | drawing only | seen; tested ("All Off" of a group) |
| ST-44 | Tools row: switch, name, "changes"/"reads" capsule, summary; tooltip = description | ToolsView.swift › `row` | drawing only | part · seen, tested (an "On" / "Off" button, name, "changes" / "reads", the first sentence); compiled (the description as the hint) |
| ST-45 | Tools footer: "Not saved yet…" / "Saved." | ToolsView.swift › `footer` | drawing only | seen, tested |
| ST-46 | … "All On" | ToolsView.swift › `footer` | drawing only | tested |
| ST-47 | … "Revert" | ToolsView.swift › `footer` | drawing only | tested |
| ST-48 | … "Save" (Return; asks first when tasks run, D-69; restarts the assistant) | ToolsView.swift › `save` | `model.switchTools(disable:enable:)` → `assistant.settingsChanged()` | part · seen (the button), tested (the button, Return, also straight after coming back to the page; not from the search field); compiled (the assistant started again) |

## 10 What the app remembers

| # | Screen or action | Swift source | Model call | GPUI app |
|---|---|---|---|---|
| K-01 | `view.selection` (SceneStorage, per window): node the window was on | WorktreeApp.swift › `MainWindow` | drawing only | tested (per window id, in the preferences) |
| K-02a | `view.window.main`: main window frame (a second main window opens offset 28 pt from the front one) | SplitMemory.swift › `WindowMemory`; WorktreeApp.swift › `MainWindow` | drawing only | part · compiled (kept when the window is moved or resized, used when it opens; a second main window opens beside the one in front) |
| K-02b | `view.window.assistant`: assistant window frame | SplitMemory.swift › `WindowMemory` | drawing only | compiled (kept on every move, used when it opens) |
| K-02c | `view.window.add-email`: Add Emails window frame | SplitMemory.swift › `WindowMemory` | drawing only | tested (kept under its name, and given back for the next opening); compiled (kept on every move by itself) |
| K-03 | `view.showHidden`: Show Hidden, app-wide | Desk.swift › `showHidden` | drawing only | tested (for every window and the next start) |
| K-04 | `view.tree.closed.<root path>`: closed nodes per tree folder | AppModel.swift › `collapsed` | drawing only | tested |
| K-05 | `view.tree.history.<root path>`: open History rows per tree folder | AppModel.swift › `historyOpen` | drawing only | part · compiled (kept by the window's logic, as the closed nodes are; not read back by a test of the window) |
| K-06 | `detail.header.compact`: one-line header | NodeDetailView.swift › `headerFold` | drawing only | tested |
| K-07 | `view.documents.sort`: documents' sort | NodeDetailView.swift › `DocumentsTab` | drawing only | tested |
| K-08 | `view.documents.history`: documents' History row open | NodeDetailView.swift › `DocumentsTab` | drawing only | tested |
| K-09 | `view.documents.closed.<node id>`: closed document folders | NodeDetailView.swift › `DocumentsTab` | drawing only | tested |
| K-10 | `documents.changes`: Changes panel on | NodeDetailView.swift › `versionStrip` | drawing only | tested (within a run of the application); compiled (the next start) |
| K-11 | `view.documents.changes.height` (AppStorage): Changes panel height (default 280) | NodeDetailView.swift › `DocumentsTab` | drawing only | tested (dragged, kept; it starts at 280) |
| K-12 | `documents.changes.pages`: Text / Pages in the Changes panel | VersionChangesView.swift | drawing only | compiled |
| K-13 | `documents.quickLook` (AppStorage): Pages / Quick Look for Office files | FilePreview.swift › `DocumentReader` | drawing only | tested |
| K-14 | `view.html.scripts` (AppStorage, default on): run HTML scripts | HTMLView.swift › `HTMLFileView` | drawing only | tested |
| K-15 | `view.files.closed.<node id>`: closed folders in Files | FilesTab.swift | drawing only | tested |
| K-16 | `view.emails.open.<node id>`: expanded conversations | EmailsTab.swift | drawing only | tested |
| K-17 | `view.mailfolders.open.<node id>`: open mail folders (Emails and Attachments; renamed with the folder) | EmailsTab.swift, NodeDetailView.swift › `AttachmentsTab`; AppModel `renameMailFolder` | drawing only | tested (the folder stays open under its new name) |
| K-18 | `view.emails.oldestFirst`: conversation order | EmailsTab.swift | drawing only | tested |
| K-19 | `view.attachments.sort`: attachments' sort | NodeDetailView.swift › `AttachmentsTab` | drawing only | tested |
| K-20 | `view.meetings.newestFirst`: meetings order (tab and link sheet) | Models.swift › `MeetingOrder.key` | drawing only | tested (the tab's order kept and read back after another node; the link sheet has no order of its own) |
| K-21 | `view.meetings.unlinkedOnly`: "Not linked anywhere" | Sheets.swift › `LinkMeetingSheet` | drawing only | tested |
| K-22 | `view.meetings.move`: "Also move the recording" | Sheets.swift › `LinkMeetingSheet` | drawing only | tested |
| K-23 | `view.workstreams.tall.<node id>`: taller lanes | NodeDetailView.swift › `WorkstreamsTab` | drawing only | tested |
| K-24 | `view.story.nav`: chapter list width:closed | StoryTab.swift | drawing only | tested (read back into the address) |
| K-25 | `view.story.language`: narrative language | StoryTab.swift | drawing only | tested (read back into the address) |
| K-26a | `view.split.documents` / `view.split.documents.closed`: Documents list width (280) and collapsed | SplitMemory.swift › `SplitPanes` | drawing only | tested (kept for Documents alone) |
| K-26b | `view.split.files` / `view.split.files.closed`: Files list width (520) and collapsed | SplitMemory.swift › `SplitPanes` | drawing only | tested (the width kept, the list closed and opened) |
| K-26c | `view.split.emails` / `view.split.emails.closed`: Emails list width (340) and collapsed | SplitMemory.swift › `SplitPanes` | drawing only | tested (kept for Emails alone, closed apart) |
| K-26d | `view.split.add-email`: Add Emails list width (420; not collapsible) | SplitMemory.swift › `SplitPanes` | drawing only | compiled (kept; not closed) |
| K-27 | `assistant.tab` (AppStorage, "chat"/"activity"): assistant tab | AssistantView.swift; WorktreeApp.swift menu | drawing only | tested |
| K-28 | `assistant.window.pinned`: assistant window pinned | AssistantView.swift | drawing only | tested |
| K-29a | `assistant.activity.cli` (default on): Activity shows CLI commands | ActivityView.swift | drawing only | tested |
| K-29b | `assistant.activity.follow` (default on): Activity follows the newest step | ActivityView.swift | drawing only | tested |
| K-30 | `assistant.prompts`: sent prompts for ↑/↓ | AssistantModel.swift › `historyKey` | drawing only | tested (kept) |
| K-31 | `shortcuts.custom`: changed hot keys only | ShortcutsView.swift › `Shortcuts`; Shortcuts.swift | `Shortcuts.set/reset` | tested |
| K-32 | Tool `.env` (`~/.tool-agents/worktree/.env`, not preferences): `WORKTREE_ROOT`, meetings folder, m365mail, untype studio, cmux, Claude Code terminal/command/model, Ghostty, herdr, `TAVILY_API_KEY`, Node.js, CLI, assistant program, provider fields, chosen provider and model | SettingsView.swift; AppModel.swift › `useRoot`; AssistantModel.swift › `choose` | `AppConfig.store`, `AssistantSettings.store` | tested (the settings are saved through `config set` into the tool's .env, mode 0600; nothing of the view's) |

## Things easy to miss

- **Menus follow the front window**: `focusedSceneValue(\.appModel)` is also set by the assistant and Add Emails windows, so Node/Assistant menu items act on their owner's model.
- **⌘⌫ conflict**: Node ▸ Move to Trash… yields to a focused text view (delete to line start) when its key is ⌘⌫.
- **Return in lists**: Project Explorer and Files rename the selection; Attachments' Return/double-click opens; mailbox-folder sheet's double-click/Return chooses at once.
- **Arrow keys**: ←/→ open/close/parent in the Project Explorer (`model.arrow`) and in Files (tree view); ←/→ step messages in the narrative's email overlay.
- **Delete key**: Documents, Files and Attachments lists ask to trash the selection (`onDeleteCommand`).
- **Edit ▸ Paste / Copy**: Files and Documents accept file URLs, PNG/TIFF/images and text; Files ⌘C copies full paths.
- **Drag and drop**: Finder folders onto the Project Explorer (become collections, synced ones ask); node rows reorder among siblings; documents onto document folders; files onto folders in Files; emails/conversations onto mail folders; attachments onto mail folders (payload is a first line `emails`/`files` + ids).
- **Focus**: the assistant input takes focus when it appears; View ▸ Search the Tree focuses the toolbar field (`searchFocusRequests`).
- **On appear / selection change**: `MainWindow.task` starts the model and restores the node; changing selection reloads the node (`loadSelection`, ten CLI reads in parallel, each failing alone) and tells the assistant; Include Nodes Inside reloads; the Documents tab selects the first document; Emails selects the first conversation and restores open folders/conversations per node; Files restores closed folders per node; Emails resets "Only the Hidden" on node change.
- **Emails' and overlay's text are read directly from `body.md`** by the app (the part after the first `---`), re-read when the email's `cleaned` stamp changes — the only file reads outside the CLI besides the viewer.
- **Reload on return to the app**: Meetings re-reads when the tab opens and on `NSApplication.didBecomeActive`.
- **Narrative reloads** when an assistant run ends (`assistant.running` → false); Workstreams reloads when Show Hidden changes elsewhere.
- **Refresh coalescing**: `refreshSoon` runs one read after another, never several at once; any change in a window (`change` → `refresh`) makes the other windows `refreshSoon`; the assistant's `changed` events are debounced 300 ms and refresh every open window.
- **Debounces / delays**: document place sent to the assistant 400 ms after it stops changing; LibreOffice rendition and version comparison wait 300 ms (walking a list with arrows starts nothing); `Waiting` shows a spinner after 250 ms; scroll-to-revealed-row waits 150 ms; hints appear after 0.45 s and vanish on any click/key/scroll; sheet-after-sheet waits 450–500 ms.
- **Task clock**: while any answer runs, `assistant.now` ticks every 5 s; a task is "possibly stuck" after 2 minutes of silence (orange/yellow marks in the header button, tasks list, tree rows, and the conversation).
- **One assistant**: showing it in one window hides it in the other; closing a main window closes its assistant/Add Emails windows; the last closed window's model is parked and reused for the next window.
- **Root change** in any window restarts the assistant and reloads every window; saving Settings re-starts every window's model and the assistant; changing tools restarts only the assistant.
- **Startup sheets**: after choosing a new root that is empty/not a tree, or after adding collections from disk, the adopt sheet opens by itself.
- **HTML pages of the tool** (Workstreams, Narrative) talk to the app through `window.webkit.messageHandlers.worktree` and get replies via `window.worktreeReply`; every request is checked against the files/versions listed for that page; files of the tree never get the channel.
- **Selection side effects**: a new node is selected (its parent opened) after Create; trashing, hiding (with Show Hidden off), releasing or removing a project collection deselects the node when it or one above it was selected; Update From Its Folders opens the node; a revealed node (reference, search hit, task row) opens every node above it.
- **Errors are never swallowed**: every change goes through `AppModel.change` (working counter → spinner in the Explorer toolbar, error → "Worktree" alert, then `refresh`); per-part load failures of a node show the first problem; Paste with an empty clipboard says so; Save from a mailbox folder lists up to 8 emails that failed.
- **Mail progress**: gather/collect stream CLI progress lines into `model.gathering` ("Finding the emails in the mailbox… n of m"), shown in the header and in the open sheet; a second run is refused while one goes.
- **Hints**: `.hint` shows the app's own tooltip panel (icons-only buttons in SlimBars and document lines); SlimBar and document line switch to icons only when narrow.
- **Resize handles**: split-pane dividers and the Changes panel edge change the cursor and persist; split panes can collapse their list to a 22-pt strip.
- **Window pin** is floating only while Worktree is the active app.
- **Activity log** is capped at 3000 entries; CLI rows are indented.
- **Prompts in the panel** reload when the focus node changes, when any prompt is edited (`Desk.promptsEdition`), or when the panel becomes shown.

## Differences decided (2026-12-13, Worktree OTH-099)

The user accepted the recommendations of OTH-098. Accepted as they are (the rows count as done):

| # | Difference | Rows |
|---|---|---|
| 4 | A failure is a line under the toolbar with "Dismiss" (Return or Escape), not an alert | D-05 |
| 5 | The assistant's question from its input: Escape no, ⌘Return yes; a plain Return never approves | AS-34, AS-36, AS-37b, AS-37c |
| 6 | "Quick Look" opens the system's program (Word and PowerPoint are drawn as pages; Excel opens outside); no `qlmanage` | V-16, V-17a |
| 11 | The window's furniture: no subtitle; the search field in the Project Explorer; Assistant and Settings on the tabs' line | W-03, W-10, W-11, W-15 |
| 13 | The narrative's email stands in the page's place (the page's engine view cannot be under anything) | PN-15 |
| 14 (part) | A PDF's text is not selectable (its pages are pictures) | V-05, V-12 |

Done instead (2026-12-13, REQ-228): icons (Lucide, by the kit; the rows, the Explorer and its counts, the bars'
buttons, chevrons, the tasks' marks); submenus (Mark As, Move To, Move to Folder, Versions, the assistant's models);
popovers for the assistant's tasks and earlier conversations; a double click on rows (a file opens, a conversation
opens or closes, a mailbox folder is chosen); a row asked for from elsewhere scrolled into view; the Changes panel's
edge dragged; spinners; the pinned assistant window made as one that stays in front; the notes as dated entries with a
multi-line editor; Markdown drawn by the kit's view (marks inside a line, links, checklists, code).

Not decisions but limits of how the application was checked: the acts that start another program (cmux, Claude
Code, untype studio, "Join", "Open in Outlook") and the system's open and save panels were not run on purpose; Linux
was not run at all.

## Remaining after step 1 (2026-12-13, REQ-229)

What is not ticked, sorted by what it needs. Eight bugs were found and fixed on the way (Worktree BUG-064 … BUG-071).

**Closable by a test (work left, nothing to decide):** S-08, S-14, S-19a, S-20; E-22 (a whole conversation
dragged), E-52, E-53, E-56, E-57, E-63, D-46, D-50 (Add Emails and the mailbox folder sheet); M-04, M-16, M-18,
M-19, M-23b (meetings and the link sheet); D-38, D-52, D-55, D-69; AS-02, AS-08, AS-19, AS-21, AS-25, AS-27, AS-30,
AS-38a (the assistant against its stand-in); ST-02, ST-04, ST-15, ST-19, ST-20, ST-21, ST-23, ST-25, ST-26, ST-33,
ST-38, ST-41, ST-42, ST-44, ST-48 (Settings); K-02a, K-02b, K-05, K-26d, W-07, H-08, DO-62, PN-12, V-06, V-09, V-10.

**To be seen live only (drawing, or keys inside a page):** PE-39 and M-02 (spinners), E-44 (scrolled to the
message), H-01, H-19, DO-48 (narrow), PN-06, PN-16, PN-18, PN-20 (the keys after a click inside the page), WS-04,
WS-05, V-04, V-12, V-17b, S-01, S-02, S-03 (the not-configured screen, started live with a setting missing).

**Not runnable here, or waiting for a decision:**
- LibreOffice is not on this Mac: DO-54, DO-63, K-12, V-14, WS-06 (the pages as pictures).
- A drop from the Finder cannot be made by a test: PE-08.
- Not built, each a choice for the user: PE-03 (git and external marks), PE-05 (the status capsule), H-18 (the
  sections as icons in the title bar), H-22 (the hints' ⓘ), V-03 (colours and line numbers: the kit's highlighter is
  a feature that brings new dependencies, syntect or tree-sitter, so it needs the dependency check first), V-05
  (plain text selectable; Markdown is), ST-16 and ST-18 ("Found on this Mac", "Beside the CLI"), V-17a and V-17c.
- Differences that came up in this step and were not among the fifteen decided: S-15a/b/c and S-16 (buttons on the
  adopt sheet's bar, not a menu), ST-09 (buttons, not a picker), A-07 (the email's subject stays in the row's text;
  what is clicked to show the email is an icon at the row's end, not the subject itself), R-02 (no kind icon), DO-65 (the first
  document is not chosen by itself), M-06 (the two sides as "Transcript: …" items, not a "Transcript" submenu).
- 72 ticked rows still name a small part that was only compiled (a spinner, a second way to the same act, several
  chosen where one was tested). The rule above says a row is ticked only when everything in it was run: either they
  go back to "part" or the looser reading is the user's decision.

