---
pr: 12492
title: "fix(notifications): show the marked-as-done toast as the rows leave"
date: 2026-11-30
area: "notifications"
crates:
  - "web"
paths:
  - "apps/web/src/features/entity/extractors-notification/notification-actions.test.tsx"
  - "apps/web/src/features/entity/extractors-notification/notification-actions.tsx"
  - "apps/web/src/features/next-soup/actions/make-mark-done-action.pending.test.tsx"
  - "apps/web/src/features/next-soup/actions/make-mark-done-action.test.ts"
  - "apps/web/src/features/next-soup/actions/make-mark-done-action.ts"
  - "apps/web/src/features/notifications-inbox/primitives/inbox-list.test.ts"
  - "apps/web/src/features/notifications-inbox/primitives/inbox-list.ts"
severity: user-facing
source: backfilled
---

# fix(notifications): show the marked-as-done toast as the rows leave

[#12492](https://github.com/macro-inc/macro/pull/12492), merged 2026-11-30.

## Symptom

_not recorded_

## Root cause

Marking a Home row done hid it at once, but its "Marked as done" toast appeared only after the write finished: first the server's answer, then the response being written into the local GraphQL cache. That toast holds the mouse's only Undo. When the cache was slow or stalled the toast arrived tens of seconds later, and until then the Undo shortcut did nothing either. On dev's deployed build, with the tab's cache engine paused for 25 s, a Home row left in 37 ms and its toast appeared at 25.8 s. The notifications inbox behaved the same way (27 ms, then 25.6 s), and even with a healthy cache its toast waited about 2 s for the server. Mail rows and the email thread view already toasted on the click (18–26 ms with the cache paused).

## Fix

The three late surfaces now work like the mail path: they push the undo entry and show the toast when the rows hide, before the write settles.

```
before:  click → hide rows → write → server → cache write → push undo + toast
after:   click → hide rows + push undo + toast → write → server → cache write
```

Undo takes the toast down at once. If the write is still pending, it waits for the write to land and then reverses exactly that write. A failed write takes its toast and undo entry back and shows the existing "Failed to mark as done".

After an early Undo, the rows come back only once the write has landed:

- Home rows and inbox rows come back once the reversal lands, as inbox rows already did. Brought back earlier, Home rows would be hidden again by the feed's own removal of the committed rows, so they would show, disappear and show again.
- Notification stack rows come back when the done lands, and the undone write is sent then. A stack brought back earlier could be marked done again, and the waiting undone write could then overtake that second Done.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/entity/extractors-notification/notification-actions.test.tsx`
- `apps/web/src/features/next-soup/actions/make-mark-done-action.pending.test.tsx`
- `apps/web/src/features/next-soup/actions/make-mark-done-action.test.ts`
- `apps/web/src/features/notifications-inbox/primitives/inbox-list.test.ts`

## Prior art

_not recorded_
