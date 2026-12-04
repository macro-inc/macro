---
pr: 12599
title: "fix(notifications): show the redo's marked-as-done toast as its rows leave"
date: 2026-12-01
area: "notifications"
crates:
  - "web"
paths:
  - "apps/web/src/features/entity/extractors-notification/notification-actions.test.tsx"
  - "apps/web/src/features/entity/extractors-notification/notification-actions.tsx"
  - "apps/web/src/features/next-soup/actions/graphql-done-operation.ts"
  - "apps/web/src/features/next-soup/actions/make-mark-done-action.pending.test.tsx"
  - "apps/web/src/features/next-soup/actions/make-mark-done-action.ts"
  - "apps/web/src/lib/queries/undo.test.ts"
  - "apps/web/src/lib/queries/undo.ts"
severity: user-facing
source: backfilled
---

# fix(notifications): show the redo's marked-as-done toast as its rows leave

[#12599](https://github.com/macro-inc/macro/pull/12599), merged 2026-12-01.

## Symptom

_not recorded_

## Root cause

Redo (Cmd/Ctrl+Shift+Z) after undoing a mark done hid the rows at once, but its "Marked as done" toast, which holds the mouse's only Undo, appeared only once the redo's write had landed. On dev's deployed build with the tab's cache engine paused, a Home row left 21 ms after the key and its toast came only when the cache resumed, 14.5 s later; a Mail row's toast came 10.7 s after the row left. With a healthy cache the Home toast still waited for the write. Mark done itself has shown its toast as the rows leave since #12492; Redo was the one path left that waited. Until then the redone entry was on neither undo stack, so an Undo shortcut pressed in that window reached the entry below it.

## Fix

```
before:  redo key → hide rows → write → server → cache → entry back on undo stack + toast
after:   redo key → hide rows + entry back on undo stack + toast → write → server → cache
```

Undo on the redo's toast works like Undo on the first toast: it takes the toast down at once, reverses the display where the first one does, and sends its own write only once the redo's write has landed, so the two can't reach the server out of order. A failed redo takes its toast down, shows the rows again and returns to the redo stack, so it can be tried again as before.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/entity/extractors-notification/notification-actions.test.tsx`
- `apps/web/src/features/next-soup/actions/make-mark-done-action.pending.test.tsx`
- `apps/web/src/lib/queries/undo.test.ts`

## Prior art

_not recorded_
