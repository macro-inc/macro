---
pr: 14895
title: "fix(crm): show one busy view error and restore view selection on failed delete"
date: 2026-12-08
area: "crm"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-database/component/Block.tsx"
  - "apps/web/src/features/crm/pipeline-adapter.tsx"
  - "apps/web/src/features/database/components/database-toolbar.test.tsx"
  - "apps/web/src/features/database/components/database-toolbar.tsx"
  - "apps/web/src/features/database/core/write-failure.ts"
  - "docs/agent-guide/crm.md"
  - "postmortems/2026/2026-12-08-pr14895-show-one-busy-view-error-and-restore-view-selection-on-failed-delete.md"
severity: user-facing
source: written
---

# fix(crm): show one busy view error and restore view selection on failed delete

[#14895](https://github.com/macro-inc/macro/pull/14895).

## Symptom

When a busy pipeline view rejected a save and a view delete (`503 CONTENDED`),
the message `"This view is busy. Try again in a moment."` appeared twice at once:
in red text under the view tabs and in a bottom-right toast. After the failed
view delete restored the view tab, selection also stayed on All records instead
of returning to the restored view.

## Root cause

`createViewControls` routed closed-menu/dialog failures (`onCreateView`,
`onShowViewAs`, `onDeleteView`) into `viewRename`'s inline error slot under the
tabs, while `onChangeView` (sort, filter, layout) reported failures in a toast,
so consecutive busy view actions rendered the same message on two surfaces at
once. In parallel, `PipelineToolbar` and `Block` optimistically cleared
`selectedViewId` to `undefined` before calling `remove` without restoring
selection when the delete failed and cache rollback brought the view back.

## Fix

Added `createViewFailureNotifier` in `write-failure.ts` so non-inline view
failures share one deduplicated toast slot (`replace`), matching `onChangeView`,
`TableTabs.onDelete`, and `option-editor`. Kept inline `role="alert"` strictly
for open inline view renames. Moved optimistic selection clearing for
`Delete view` into `createViewControls` with a selection-epoch, table, and
not-found guard so failed deletes return selection (and focus) to the restored
view without overriding later user navigation.

## How it was found

Observed during live dev verification of `#14755` while blocking pipeline `/ops`
saves with `503` and attempting to sort and then delete a named view.

## Prevention

Added unmocked regressions in `database-toolbar.test.tsx` covering single-surface
failure reporting with no inline alert, selection restoration on busy delete,
preserving mid-flight switches to another view or All records, skipping
re-selection on `NOT_FOUND`, inline rename error retention, and toast
replacement across consecutive busy failures. Four of the new assertions failed
before the fix and all six pass after it.

## Prior art

- #14755: added typed `CONTENDED` (503) busy-view messaging and immediate cache
  rollback in `createPipelineViews.remove()`, leaving caller-owned selection
  rollback and single-surface error reporting unhandled.
- #13961: persisted `selectedViewId` in browser preferences with `undefined`
  meaning All records, so optimistically clearing selection on delete sticks on
  All records after cache rollback unless restored.
- #13575: do not pair a toast with feedback already shown inline; report an
  action's outcome on one surface.
- #13056: restoring an optimistically removed item to cache does not restore UI
  selection on its own; return selection explicitly once the item is back
  without overriding later navigation.
- #13708: failed optimistic updates must undo only their own change and preserve
  any newer user action made while in flight.
