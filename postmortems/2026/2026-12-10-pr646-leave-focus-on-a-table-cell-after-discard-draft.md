---
pr: 646
title: "fix(crm): leave focus on a table cell after Discard draft"
date: 2026-12-10
area: "crm"
crates:
  - "web"
  - "docs"
paths:
  - "apps/web/src/features/database/components/database-table.test.tsx"
  - "apps/web/src/features/database/components/database-table.tsx"
  - "apps/web/src/features/database/views/database-records-view.test.tsx"
  - "apps/web/src/features/database/views/database-records-view.tsx"
  - "apps/web/tests/functional/database-cell-saving.spec.ts"
  - "apps/web/tests/functional/database-cell-saving/fixture.tsx"
  - "docs/agent-guide/databases.md"
  - "postmortems/2026/2026-12-10-pr646-leave-focus-on-a-table-cell-after-discard-draft.md"
severity: user-facing
source: written
---

# fix(crm): leave focus on a table cell after Discard draft

[#646](https://github.com/macro-inc/macro-internal/pull/646).

## Symptom

In a pipeline or database table, Discard draft on a "may already be saved" notice left focus on the table itself, and so did Retry or dismissing a failed edit whose row had left the view. From there the arrow keys did nothing and Tab went to the column headers, so a keyboard user had to click back into the grid.

## Root cause

When #635 made these notices return focus to the edited cell, the table's `focusCell` fell back to focusing the grid element whenever the cell was missing or not given. The grid's arrow-key handling only moves from a focused cell, so that fallback was a dead end.

## Fix

`focusCell` falls back to the cell that last had focus, then the cell now in its row's place (same column, else the first), then the first row in view, and only focuses the grid when the table has no rows. It takes the row about to go, the discarded draft or the record a Retry deletes, and never picks it: the first version of this fix focused a cell inside the discarded draft, so focus fell to the page once the row went. The last cell's place is read when the notice closes, so rows added above it meanwhile don't shift the target, and the first row in view keeps a long table from jumping to the top.

## How it was found

Walking #635 on dev: after Discard draft, ArrowDown did nothing. The page-focus regression in the first version of the fix was found in review.

## Prevention

Table tests cover each fallback, the leaving row and a hidden last column. View tests discard a draft after Tab (its editor still open) and after returning to the draft, from the save error and from the draft's own notice, and retry a cancelled delete; each asserts the exact cell focus lands on. A browser spec checks that ArrowUp moves after Discard draft. Each fails on the code before this fix.

## Prior art

- #635 (show a cell is saving until its save lands): made the notices return focus, with the grid as the fallback this replaces.
- #542 (return focus to Pipeline actions when its dialogs close): the same surface; a list of targets that ends at a container that can hold focus.
- #606, #581, #597: a control that unmounts with its row drops focus to the page; move it to a neighbour that stays.
- macro-inc/macro#13703 (keep focus on the record after archive or restore): an ordered fallback chain to a surviving target.
