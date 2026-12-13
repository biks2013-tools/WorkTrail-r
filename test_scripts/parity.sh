#!/usr/bin/env bash
# Runs the side-by-side check against upstream (crates/worktrail/tests/parity.rs): the same commands to Worktree's
# command and to worktrail, each on a temporary folder of its own; answers, exit codes and files are compared.
# Needs node, cargo, and upstream built (../worktree/dist/src/main.js). Nothing of upstream is changed or rebuilt.
#   test_scripts/parity.sh [path to upstream's dist/src/main.js]
set -euo pipefail
cd "$(dirname "$0")/.."
UPSTREAM="${1:-$PWD/../worktree/dist/src/main.js}"
[ -f "$UPSTREAM" ] || { echo "error: upstream's program is not at $UPSTREAM (build Worktree, or give its path)." >&2; exit 2; }
command -v node >/dev/null || { echo "error: node is not on PATH." >&2; exit 2; }
WORKTRAIL_UPSTREAM_CLI="$UPSTREAM" cargo test -p worktrail --test parity -- --ignored --nocapture
# Stopping a send cancels it (the stand-in mail command needs node too).
cargo test -p worktrail --test send_cancel -- --ignored
