# Clinical for Claude Code

Lets Claude read Clinical's scan results, point at files in the running app, and plan a
cleanup with you. Scans stay read-only; Claude can queue items with a reason and, only
after you say yes in the conversation, move the queue to the Trash (restorable from
History).

## Install

1. Build and install the MCP server so `clinical-mcp` is on your `PATH`:

   ```bash
   cargo install --locked --path apps/clinical-mcp
   ```

2. Add this folder as a plugin (for example with `/plugin` and a local marketplace, or
   `claude --plugin-dir plugins/clinical`).
3. Open Clinical and turn on **Settings → Claude (MCP) → Let Claude connect**. The app then
   writes `remote.json` (port and a random token, readable only by you) into its data
   folder; the server reads it to reach the app on `127.0.0.1`. Reading scans works with
   the switch off.

`STORAGE_CLINIC_DATA_DIR` points both the app and the server at another data folder.

## Use

Run `/clinical what is taking space in Downloads?` or just ask. Tools:

| Reads the scans | Drives the app |
| --- | --- |
| `list_scans`, `scan_overview`, `search_files`, `folder_sizes`, `list_findings`, `compare_scans` | `app_status`, `show_in_app`, `show_finding_in_app`, `search_in_app`, `start_scan`, `run_image_check`, `queue_for_cleanup`, `move_queue_to_trash` |

Every move made through Claude is logged with your words in `ai-actions.log` in the app's
data folder.
