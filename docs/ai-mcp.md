# Claude through MCP

`apps/clinical-mcp` is an MCP server (stdio, built with the official `rmcp` SDK) that lets
an AI read Clinical's results and drive the running app. The Claude Code plugin in
`plugins/clinical` registers it with a `/clinical` command and a `clinical-cleanup` skill.

## Two paths

- **Reading** opens `scans.sqlite3` in the app's data folder through `scan-store`:
  `list_scans`, `scan_overview`, `search_files`, `folder_sizes`, `list_findings`,
  `compare_scans`. Answers are JSON with sizes as bytes and text, ages, risk and cleanup
  evidence. Nothing is written.
- **Acting** goes through the app's local remote (`crates/clinical-remote`). The app binds
  `127.0.0.1` on a random port and writes `remote.json` (port, 256-bit random token, pid)
  with mode 0600. Each request carries the token; a wrong token is refused before the app
  sees the command. Commands run on the app's main thread through the same functions as
  its buttons: `app_status`, `show_in_app` (opens the folder in the Space Map, selects the
  item and shows Claude's note above its details), `show_finding_in_app`,
  `search_in_app`, `start_scan`, `run_image_check`, `queue_for_cleanup`,
  `move_queue_to_trash`.

## Turning it on

The remote is off until **Settings → Claude (MCP) → Let Claude connect** is switched on
(saved as `claude_remote=1` in the preferences). Off, nothing listens and no ticket exists;
switching it off drops the listener and removes `remote.json`. The section shows whether it
is listening and copies `claude mcp add clinical clinical-mcp` for setup.

## Cleanup rules

- `queue_for_cleanup` only queues. Exact duplicates are checked against their kept copy;
  other items are queued as a finding when they are one, otherwise as an indexed item, as
  when the user picks it. Each queued item shows a "Claude" chip with the reason.
- `move_queue_to_trash` is a deliberate exception to "confirm in the app": the user chose
  that a yes in the conversation is enough. The tool requires the user's own words, which
  are appended with the item paths to `ai-actions.log` in the data folder and shown in a
  toast. The move itself is unchanged: every item is revalidated and journaled, goes to
  the system Trash and can be restored from History.
- The server's instructions and the skill tell Claude to ask before queueing and before
  moving, to never suggest Protected items, and to leave look-alike photos to the user.

## Not covered yet

The remote is plain loopback TCP on every platform (no named pipe). Release packages do
not ship `clinical-mcp` yet; install it with `cargo install --locked --path
apps/clinical-mcp`.
