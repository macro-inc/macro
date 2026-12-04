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
source: backfilled
---

# fix(soup): return notification-backed items to list on undo mark-done

[#3783](https://github.com/macro-inc/macro/pull/3783), merged 2026-06-04.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Marking a notification-backed item (channel/chat/doc) done only flipped a notification `done` overlay and relied on `notDoneFilter` to hide it; once the server confirmed, a sync event cleared the overlay and a stale notification refetch re-inserted the item not-done, re-adding it to the soup feed before the user could even undo. Now mark-done removes every marked entity from the soup feed cache (authoritative, the way emails already worked) and undo restores it via the cache rollback plus a notification re-insert so it passes `notDoneFilter` again.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
