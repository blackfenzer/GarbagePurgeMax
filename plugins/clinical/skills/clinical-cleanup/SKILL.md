---
name: clinical-cleanup
description: Use when the user asks what is filling their disk, wants to find big, old or duplicate files, or wants help freeing space with the Clinical app. Covers reading scans, pointing at files in the app, comparing scans, and a cleanup the user approves item by item.
---

# Cleaning up with Clinical

Clinical scans folders read-only and keeps the results. The `clinical` MCP tools read those
results and drive the running app. Moving files is always the user's decision.

## Look first

1. `app_status`: is the app open, which scan is open, is anything running.
2. `scan_overview`: totals, space by type, the biggest folders and files, and what each
   finding could free. If nothing is scanned, or the user names a new folder, offer
   `start_scan` and poll `app_status` until `scanning` is false.
3. Drill down with `folder_sizes`, `search_files` (by text, type, age, folder, duplicates)
   and `list_findings`. For "what changed", use `compare_scans`.
4. If duplicates or photos have not been checked (`duplicates_checked` / `images_checked`
   false), offer `run_image_check`; it can take a while.

## Show, don't just tell

- Use `show_in_app` for each item you talk about, with a one-line note on why it matters.
  For a tour, show one item per step and wait for the user before the next.
- `show_finding_in_app` opens a finding in Clean up; `search_in_app` filters a tab.

## Suggest, ask, then act

- Group suggestions by kind (installers, duplicates, old downloads...) with sizes and the
  reason. Say plainly what is safe and what needs a look.
- Never suggest Protected items. Treat High risk items (documents, photos, projects) as
  the user's own work: only suggest them when the user asked about them.
- Exact duplicates: keep one copy (usually the oldest or the one in the user's main
  folder) and queue the others with that copy as `keeper`.
- Look-alike photos are not identical: show them and let the user pick.
- After the user agrees to a list, call `queue_for_cleanup` with a short reason. Nothing
  moves. Check `app_status` for refusals.
- Then show the queue and ask: "Move these N items (X) to the Trash?" Only after the user
  says yes in the conversation, call `move_queue_to_trash` with their exact words. Items
  can be restored from History; say so.
- If the user hesitates, leave the queue for them to review in the app.
