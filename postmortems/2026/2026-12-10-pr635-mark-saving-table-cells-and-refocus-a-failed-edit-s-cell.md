---
pr: 635
title: "fix(crm): mark saving table cells and refocus a failed edit's cell"
date: 2026-12-10
area: "crm"
crates:
  - "web"
  - "docs"
paths:
  - "apps/docs/product/databases.mdx"
  - "apps/web/src/features/database/components/database-table.tsx"
  - "apps/web/src/features/database/components/grid-cell.tsx"
  - "apps/web/src/features/database/primitives/draft-rows.ts"
  - "apps/web/src/features/database/primitives/table-controller.ts"
  - "apps/web/src/features/database/views/database-records-view.test.tsx"
  - "apps/web/src/features/database/views/database-records-view.tsx"
  - "apps/web/tests/functional/database-cell-saving.spec.ts"
  - "apps/web/tests/functional/database-cell-saving/fixture.tsx"
  - "apps/web/tests/functional/database-cell-saving/index.html"
  - "apps/web/tests/functional/vite.config.ts"
  - "docs/agent-guide/databases.md"
  - "postmortems/2026/2026-12-10-pr635-mark-saving-table-cells-and-refocus-a-failed-edit-s-cell.md"
severity: user-facing
source: written
---

# fix(crm): mark saving table cells and refocus a failed edit's cell

[#635](https://github.com/macro-inc/macro-internal/pull/635).

## Symptom

In a pipeline table, an edited cell showed its new value at once and looked saved while the write waited in the queue or on the server, up to 13–49 s on dev; when the server then refused it, the value reverted without any sign it had never been saved. The board, the timeline and the record panel already marked a saving row. After pressing Retry or dismissing a failed save's notice, keyboard focus fell to the page, so the next arrow key or Tab started from the top.

## Root cause

The shared database table drew cells only from the optimistic rows and never asked the table controller which writes were still pending, so nothing distinguished a queued value from a saved one. A record typed into the empty row keeps its draft id in the grid for the life of the view, while its writes carry the server id, so even a pending check by row id would have missed it. The failure notice's Retry button turns disabled while the retry is queued and the notice unmounts when the failure clears; Chromium drops focus from a focused control that becomes disabled or is removed, and nothing put it back.

## Fix

The controller exposes `cellPending(rowId, columnId)` from its pending cell and clear writes, and the records view combines it with the draft rows: a draft's typed values count until they are acknowledged, and a saved draft's edits are matched through its server id. The grid marks such a cell `aria-busy` and dims its value, except while its editor is open. A new table control, `focusCell`, reuses the table's focus-on-reveal path; Retry and dismiss call it with the failed edit's cell (mapped back to its draft row) before the notice goes, Discard draft focuses the table because its row goes away, and Refresh, which keeps its notice open, leaves focus where it is.

## How it was found

A dev walk of the pipeline write-queue fix (#628) found the table had no saving mark, and its PR listed it as left out. The focus drop was found walking the failure notice with the keyboard.

## Prevention

Unit tests check that an edited cell and a new record's cells are busy until their writes land, that Retry and dismiss return focus to the failed cell (for a new record too), and that Refresh keeps focus on its notice; a browser test checks the dimmed value, an undimmed open editor and focus after Retry and dismiss in Chrome. Each fix's tests fail without it.

## Prior art

- #628 (keep a pipeline edit until it is saved or shown as failed): the same optimistic value with no pending mark; it left the table's mark out.
- #622 (show a list archive as saving until the server confirms): a saving state kept visible until confirmation.
- #625 (keep keyboard focus on a record's archive after a refused save): focus lost to a control disabled while its save is pending.
- #588 and #597 (keep Save, Add and Retry focusable while they save): Chromium drops focus from a focused control that turns disabled.
