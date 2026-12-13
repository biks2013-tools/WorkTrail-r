<toolName>
    <objective>
        worktrail is WorkTrail-r's command line: Worktree (../worktree) ported to Rust. It tracks projects and topics as a tree of plain folders (nodes with ids, notes and references between nodes) and answers as JSON. All 162 of upstream's commands are ported.
    </objective>
    <command>
        worktrail &lt;group&gt; &lt;command&gt; [arguments] [options]
        (binary `worktrail`, built from crates/worktrail with `cargo build`; `worktrail help` prints the full text, `worktrail commands` lists every command as JSON)
    </command>
    <info>
        ## Configuration

        No defaults and no fallbacks: a missing setting is an error of kind `config` naming the variable.
        Resolution, lowest to highest priority: shell environment, `~/.tool-agents/worktrail/.env` (folder 0700, file 0600), `./.env`, command-line flags.

        | Variable | CLI flag | Required by | Purpose |
        |---|---|---|---|
        | WORKTRAIL_ROOT | --root | every command | The folder that holds the tree; must be an absolute path |
        | WORKTRAIL_MEETINGS_DIR | --meetings-dir | `meeting …`, `check`, `search`, `trash …`, and `workstream detect / page` and `story sources` of a node that links to a meeting | Where untype saves meeting folders |
        | WORKTRAIL_STUDIO_COMMAND | — | `meeting open` | The untype-studio executable |
        | WORKTRAIL_CLAUDE_TERMINAL | — | `node claude` | Where Claude Code opens: cmux, ghostty or herdr |
        | WORKTRAIL_CMUX_COMMAND, WORKTRAIL_GHOSTTY_APP, WORKTRAIL_HERDR_COMMAND | — | `node claude`, the one of the chosen terminal | The cmux command, the Ghostty app, the herdr command |
        | WORKTRAIL_CLAUDE_COMMAND | — | `node claude` | What starts Claude Code in the terminal, e.g. claude |
        | WORKTRAIL_CLAUDE_MODEL | — | optional for `node claude` | The model Claude Code starts with; not set: Claude Code's own choice (upstream's design: a list of one exception, not a default) |
        | WORKTRAIL_APP_NODE | — | `assistant …` (but `use`, `enable`, `disable` of what is known), `deck …` | The Node.js that runs the assistant's program and the scripts of decks, e.g. /opt/homebrew/bin/node. Upstream needs none (it runs in Node); here it is asked for, with no fallback |
        | WORKTRAIL_APP_AGENT | — | `assistant …` | The built assistant (agent/dist/src/main.js) |
        | WORKTRAIL_APP_CLI | — | the app | The worktrail program the app runs |
        | WORKTRAIL_AGENT_LLM_PROVIDER, WORKTRAIL_AGENT_LLM_MODEL | — | the assistant (`assistant use` writes them) | The assistant's model provider and model |
        | WORKTRAIL_AGENT_TOOLS_OFF | — | optional (`assistant disable / enable` write it) | The assistant's tools that are switched off, with commas between; not set: none is off |
        | TAVILY_API_KEY | — | `web search` | The key of the Tavily search service, from tavily.com; a secret: `config show` never prints it. It has no expiry date of its own; a paid plan's key is renewed at tavily.com |
        | WORKTRAIL_TEST_TAVILY_URL, WORKTRAIL_TEST_WEB_URL | — | tests only | Read from the shell only; accept only http://127.0.0.1:<port> |
        | WORKTRAIL_SOFFICE_COMMAND | — | `file render`, and `file pictures` and `doc version changes --pictures` when the file is a Word or PowerPoint file (not for a PDF) | LibreOffice's `soffice`, e.g. /opt/homebrew/bin/soffice; set it in the shell or in a `.env` file |
        | WORKTRAIL_MAIL_COMMAND | --mail-command | the commands that reach the mailbox (`email search / peek / folders / add / gather / collect`, `email inbox --set / --open`, `mailbox …`, `mail draft / show / update / open / send`, `doc mail`) | The mail command (m365mail, or rmail on Linux/Windows) |

        The tool itself calls no LLM. The assistant (a Node program the tool runs: `assistant …`) does; its providers and their variables under their vendor names are listed by `assistant providers` and kept in the same `.env` (`config set`, `assistant use`).

        ## Node references

        A node is a path from the root ("Bank/AI Hub/Project X"; a segment is a folder name or a title), `@<id>`, or a single name that is unique in the tree. The root is "/".

        ## Output and errors

        JSON on stdout (`tree` prints text unless `--json`). Errors are JSON on stderr as `{"error": {"kind", "message"}}`; exit code 1, or 2 for a usage error.
        Global options: `--help`/`-h`, `--version`/`-V`.

        ## Ported commands

        - `commands` — every command as JSON
        - `init` — create the root folder and its marker
        - `tree [<node>] [--depth <n>] [--json]`
        - `scan [<folder>] [--depth <n>]` — candidates for nodes; writes nothing
        - `adopt --node <path>=<kind>...` — make existing folders nodes, in place
        - `refresh [<node>] [--dry-run]` — bring the tree up to date with folders changed outside the tool
        - `top add <folder>... --kind folder|project|topic`, `top remove <node>`, `top list`
        - `node add <parent> <title> --kind folder|project|topic [--status <text>] [--tag <t>]...`
        - `node show <node>`
        - `node set <node> [--title <t>] [--kind <k>] [--status <text>] [--tag <t>]... [--untag <t>]...`
        - `node rename <node> <new-title>`, `node move <node> <new-parent>`
        - `node remove <node> --confirm` — moves to `<root>/.trash`; nothing is erased
        - `node release <node>`, `node hide|unhide <node>`, `node archive|unarchive <node>`
        - `node order <parent>|/ [<child>...]`
        - `note add <node> <text>|-`, `note show <node>`
        - `ref add <from> <to> [--note <text>]`, `ref remove <from> <to>`, `ref list <node>`
        - `trash list`, `trash restore <item> [--to <folder>]` — what was removed, and putting it back where it was
        - `trash delete <item>... --confirm`, `trash empty [--older-than <days>] --confirm` — erase for good; the only commands that erase, only direct children of a `.trash`, and without `--confirm` they only say what would go
        - `file list <node> [--recursive]`, `file mark <node> <path>... --as document|meeting|email|attachment|none`, `file hide|unhide <node> <path>...`
        - `annotate <node> <path> <text>` — the user's note on a file, folder, document, email or attachment; an empty text takes it away
        - `file add <node> <source>... [--to <folder>] [--keep-both]` — copies from outside; nothing is replaced
        - `file mkdir <node> <path>`, `file move <node> <path>... --to <folder>`, `file rename <node> <path> <new-name>`
        - `file remove <node> <path>... --confirm` — to the trash
        - `file zip <node> <path>... --to <file.zip>`, `file unzip <node> <path> [--to <folder>] [--list]` — additions only
        - `file show <node> <path> [--offset <n>] [--limit <n>]` — the text of a text, Word, Excel or PowerPoint file, in parts
        - `attachment copy <node> <file>... --to <folder>`
        - `work write <node> <task> <name> <file>|- [--overwrite]`, `work list <node>`, `work clear <node> <task>`
        - `doc write <node> <name> <file>|- [--overwrite] [--folder <folder>]`, `doc add <node> <source>... [--folder <folder>] [--keep-both]`
        - `doc list <node> [--recursive]`, `doc show <node> <name>`, `doc rename <node> <name> <new-name>`, `doc remove <node> <name>... --confirm`
        - `doc archive|unarchive <node> <name>|<path>...`, `doc move <node> <name>... (--to <folder> | --out)`
        - `doc folder list|add|rename|remove …`, `doc version list|link|unlink …`

        - Mail (through the mail command; saved emails are copies, the mailbox is never changed but as said here):
          `email search <text> [--top <n>] [--not-in <node>] [--after <yyyy-MM-dd>]`, `email peek <message-id>`, `email folders [--match <text>]`,
          `email add <node> <message-id> [--thread] [--no-attachments] [--attachment <name-or-id>]... [--note <text>]`,
          `email list <node> [--recursive] [--preview]`, `email show`, `email checked <node> [--at <time>]`, `email hide|unhide`, `email remove <node> <email> --confirm` (to the trash),
          `email disclaimers <node> <email>...`, `email clean <node> <email> (--hash <h> --lines <from-to>... | --restore)`, `email clean <node> --plan -`,
          `email folder list|add|rename|remove`, `email move <node> <email>... (--to <folder> | --out)`,
          `attachment list|review|mark|move|archive|unarchive|keep`, `attachment remove <node> <file>... --confirm` (to the trash)
        - `email inbox <node> [--set <folder> | --clear] [--open]`, `email gather <node> [--confirm] [--only <key>]...` (moves the node's saved emails into its mailbox folder; lists without --confirm), `email collect <node> [--confirm]` (saves what is in that folder; reads only)
        - `mailbox mkdir <folder>`, `mailbox move <folder> (--to <folder> | --top-level) [--confirm]`, `mailbox rename <folder> <new name> [--confirm]` — never a system folder, never Deleted Items; no command deletes a folder
        - `mail draft <node> [--reply|--reply-all|--forward <email>] [--recipient <a>]... [--subject <s>] [--body <text>|-] [--attach <file>]...`, `mail list|show|update|open`,
          `mail send <node> <draft> --hash <hash> --confirm` — the only command that sends: a draft made from that node, unchanged since `mail show` gave the hash; files are attached only from the node
        - `doc make <node> <name> <file>|- [--overwrite] [--folder <folder>]` — a Word file from Markdown, an Excel or PowerPoint file from JSON (the name's ending says which); pictures and diagrams as upstream's
        - `doc new <node> <name> [--folder <folder>]` — an empty Word, Excel or PowerPoint file; never replaces one
        - `doc version changes <node> <name> [--against <name>] [--pages <n,n-m,…>] [--removed <n,n-m,…>] [--pictures] [--pair <n>:<m>]` — the parts of a document against the version before it
        - `file render <file>` — a PDF of a Word or PowerPoint file of the tree, by LibreOffice, kept in the tool's folder
        - `file pictures <node> <path> [--pages <n,n-m,…>] [--save | --work <task>] [--overwrite]` — PNG pictures of pages (macOS: PDFKit), kept in the tool's folder; with `--save` among the node's documents
        - `doc mail <node> <name>... [--recipient <a>]... [--subject <s>] [--no-open]` — a draft with documents attached; never sent
        - `config show|check`, `config set <NAME> <value>|-`, `config unset <NAME>...` — the tool's `.env` (0600); a secret is never printed
        - `assistant providers|tools`, `assistant use <provider> <model>`, `assistant test`, `assistant enable|disable <tool>...`, `assistant ask <node> <text>|-` (unattended: every change that needs a yes is refused), `assistant conversations|conversation|history|move|forget` — run the assistant's program (Node) and give its answer
        - `node claude <node> [--new] [--dry-run]` — Claude Code in a terminal (cmux, Ghostty, herdr) in the node's folder
        - `skill list|show|add|remove` — links to folders with a SKILL.md; nothing of a skill is ever run
        - `prompt list|add|update|remove|off|on` — the user's prompts at three levels (`--app`, a project collection, a project)
        - `meeting available|link|unlink|list|where|transcript|open`, `meeting move <node> <meeting> [--back]` — untype's recordings, linked by reference; only `meeting move` moves a recording's folder, whole and unchanged
        - `search <text> [--in <node>] [--transcripts]`, `check` — search and the integrity check
        - `deck build|export|shots` — nbg-design decks, by that skill's six named scripts only, on a temporary copy
        - `workstream detect|pages|pictures|save|clear|hide|unhide|page <node> …` — the versions of a node's documents and attachments (ids are hashes of their text, the same as upstream's), what was said about them, and the HTML page in the tool's folder
        - `story sources|save|show|clear|page <node> …`, `story export <node> --to <file.html> [--language en|el] [--overwrite]` — the node's story in chapters with checked references; the page escapes all of its text
        - `web search <text> [--top <n>] [--topic …] [--since …] [--site <domain>]...` (Tavily), `web read <address> [--offset <n>] [--limit <n>]` — only public http(s) addresses, checked on the address connected to and after every redirect; no cookies, nothing kept

        ## Examples

        worktrail --root /tmp/wt-test init
        worktrail --root /tmp/wt-test node add / "Bank" --kind folder
        worktrail --root /tmp/wt-test tree --json
        worktrail --root /tmp/wt-test node remove "Bank" --confirm

        ## Build and test

        `cargo build`, `cargo test`; `test_scripts/parity.sh` runs the same commands against upstream's CLI and compares answers and files. The cargo build folder must be on a local disk (CARGO_TARGET_DIR or build.target-dir), not on the shared volume. Never run the program against the real data folder or mailbox while it is being built; use temporary folders.

        In process (since phase 6): the crate `worktrail` is a library as well. `worktrail::Engine::call(argv, &Given)`
        runs one command through the same table as the program and answers its JSON value (or its text, or the
        help), with the settings, home and working folder the engine was built with. `Given` carries the input for
        an argument "-" (without one such a command is a usage error; the process's own input is read only by the
        program) and a listener for the steps of `--progress`. The view logic (`crates/worktrail-view`) is used
        over it through its own trait `Commands`.
    </info>
</toolName>
