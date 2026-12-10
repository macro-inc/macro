---
pr: 734
title: "fix(crm): stop Enter into a preview row from throwing in a table"
date: 2026-12-10
area: "crm"
crates:
  - "web"
paths:
  - "apps/web/src/features/database/components/database-table.tsx"
  - "apps/web/src/features/database/components/database-table.test.tsx"
  - "postmortems/2026/2026-12-10-pr734-stop-enter-into-a-preview-row-from-throwing-in-a-table.md"
severity: user-facing
source: written
---

# fix(crm): stop Enter into a preview row from throwing in a table

[#734](https://github.com/macro-inc/macro-internal/pull/734).

## Symptom

In a CRM pipeline or database table, pressing Enter in a cell editor moved editing to the row below as expected, but also threw "TypeError: Cannot read properties of undefined (reading 'rowId')" into the browser console and error tracking. Tab into the next row threw the same way. Nothing looked wrong on screen.

## Root cause

`editRequestedCell` in `apps/web/src/features/database/components/database-table.tsx` turns a preview row live with `upgrade()` before looking up the requested editor. `upgrade()` mounts the row's cells synchronously, and each cell's `onReady` calls `register()`, which calls `editRequestedCell` again. That nested call found the editor, cleared `pendingEdit` and opened the edit. The outer call then read `pendingEdit.rowId` from the cleared value and threw. The edit still opened, because the nested call had already done it.

## Fix

`editRequestedCell` keeps the request it started with in a local and returns when `pendingEdit` is no longer that request after the upgrade, since the nested call has handled it (or a newer request replaced it). The rest of the function reads the local instead of the shared variable.

## How it was found

Seen in the browser console during a dev check of the pipeline table, then traced by reading the code.

## Prevention

Two table tests scroll so the rows mount as previews, open a cell editor in one row and press Enter, or Tab from the last column, to move into the preview row below. They fail on the code before this fix with the reported TypeError (caught through the window's error event, as a browser reports it) and pass with it.

## Prior art

- [macro-inc/macro#8153](https://github.com/macro-inc/macro/pull/8153) (`postmortems/2026/2026-10-16-pr8153-polish-editing-and-keyboard-navigation.md`): added the consume step in `editRequestedCell` that clears `pendingEdit` partway through; a function that clears shared pending state partway must read it into a local first.
- [macro-inc/macro#7539](https://github.com/macro-inc/macro/pull/7539) (no postmortem): introduced preview rows and the `upgrade()` call at the top of `editRequestedCell`, which re-enters it through `register()`.
- No earlier fix of this failure, or of an uncaught error from Enter or Tab in the grid, was found.
