---
pr: 666
title: "fix(crm): move focus to a cell when the refresh notice clears"
date: 2026-12-10
area: "crm"
crates:
  - "web"
  - "docs"
paths:
  - "apps/web/src/features/database/components/database-table-notices.tsx"
  - "apps/web/src/features/database/views/database-records-view.test.tsx"
  - "apps/web/src/features/database/views/database-records-view.tsx"
  - "apps/web/tests/functional/database-cell-saving.spec.ts"
  - "apps/web/tests/functional/database-cell-saving/fixture.tsx"
  - "docs/agent-guide/databases.md"
  - "postmortems/2026/2026-12-10-pr666-move-focus-to-a-cell-when-the-refresh-notice-clears.md"
severity: user-facing
source: written
---

# fix(crm): move focus to a cell when the refresh notice clears

[#666](https://github.com/macro-inc/macro-internal/pull/666).

## Symptom

In a database or pipeline table, when "The latest data could not be refreshed." cleared with focus on its Refresh button, after pressing Refresh or after a reload in the background, focus fell to the page and the arrow keys did nothing until the person clicked back into the table.

## Root cause

The notice unmounts as soon as a refresh succeeds, and nothing moved focus off its Refresh button first, so the browser dropped focus to the page. The save-error notices hand focus back from their buttons' own handlers, but this notice can also clear without any press.

## Fix

The records view watches the notice's own condition and, when it turns off while the notice holds focus, focuses the cell that last had focus (or the one now in its place) through the table's existing fallback. It runs before the notice leaves the page and never while the view is torn down. Review caught that an earlier version, which did this from the notice's cleanup, read the view's props during teardown and threw when a host closed the table with focus on Refresh.

## How it was found

Walking the save-error focus fixes on dev: after a failed refresh cleared, the arrow keys stopped working.

## Prevention

View tests clear the notice with its Refresh button and with a reload in the background, and check focus is back in the cell that last had it; another closes the whole view with focus on Refresh and checks nothing throws. A browser spec does the same on desktop with the keyboard and on a phone with touch, then moves with the arrow keys. All fail on the code before this fix, and the teardown test fails on the cleanup-based version.

## Prior art

- macro-inc/macro-internal#635 and #646: the save-error notices and Discard draft hand focus to a cell; this reuses that fallback.
- macro-inc/macro#13391 (return focus to the list when Clear takes the toolbar away): restore focus only when the vanishing control held it.
- macro-inc/macro#13606 (move the keyboard off a clicked message): a plain blur leaves focus on the page; hand it to a known owner.
- macro-inc/macro#8228 (move list focus to the row that replaces a removed one): restore to the neighbour in the removed element's place.
- macro-inc/macro#13130 (keep the keyboard where it was after a toast's Undo): the same loss from a notice button that removes itself.
