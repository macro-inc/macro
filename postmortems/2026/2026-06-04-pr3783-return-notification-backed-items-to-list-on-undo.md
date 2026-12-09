---
pr: 3783
title: "fix(soup): return notification-backed items to list on undo mark-done"
date: 2026-06-04
area: "soup"
crates: []
paths:
  - "js/app/packages/app/component/next-soup/actions/make-mark-done-action.ts"
  - "js/app/packages/app/component/next-soup/utils.ts"
  - "js/app/packages/queries/notification/user-notifications.ts"
severity: user-facing
source: enriched
---

# fix(soup): return notification-backed items to list on undo mark-done

[#3783](https://github.com/macro-inc/macro/pull/3783), merged 2026-06-04.

## Symptom

A notification-backed Soup item could return to the feed after mark-done, before the user chose Undo. Undo could also fail to restore it after notification cache removal.

## Root cause

Only emails were removed from the Soup feed cache. Other entities relied on a notification overlay, which could be cleared or lose its backing cache item during notification updates.

## Fix

Pass all marked entity IDs to the optimistic Soup removal in `next-soup/utils.ts`. Snapshot their notifications with `snapshotUserNotifications` before updating and restore them as part of rollback along with the feed entries.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
