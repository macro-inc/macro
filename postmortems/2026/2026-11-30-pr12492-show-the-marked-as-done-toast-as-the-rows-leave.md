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
source: enriched
---

# fix(notifications): show the marked-as-done toast as the rows leave

[#12492](https://github.com/macro-inc/macro/pull/12492), merged 2026-11-30.

## Symptom

Marking a row done removed it immediately, but the toast and Undo became available only after a potentially slow write.

## Root cause

The Home and notification paths waited for server and local cache settlement before pushing undo and showing the toast.

## Fix

Create the undo entry and show the toast when the rows hide in the mark-done paths. Let an early undo wait for the original write while immediately dismissing the toast.

## How it was found

Timing with the cache worker paused showed rows disappearing immediately and toasts arriving about 26 seconds later.

## Prevention

Cover pending writes in `make-mark-done-action.pending.test.tsx` and notification actions in `notification-actions.test.tsx` and `inbox-list.test.ts`.

## Prior art

None found.
