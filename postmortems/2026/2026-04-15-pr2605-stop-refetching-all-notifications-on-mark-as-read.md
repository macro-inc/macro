---
pr: 2605
title: "fix(notifications): stop refetching all notifications on mark-as-read"
date: 2026-04-15
area: "notifications"
crates: []
paths:
  - "js/app/packages/queries/notification/user-notifications.ts"
severity: user-facing
source: backfilled
---

# fix(notifications): stop refetching all notifications on mark-as-read

[#2605](https://github.com/macro-inc/macro/pull/2605), merged 2026-04-15.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

- `notificationsMutationSuccessCallback` was calling `invalidateQueries` without `refetchType`, which defaults to `'active'` — triggering an immediate `GET /user_notifications?limit=500` every time a notification mutation succeeds
- Opening a channel from the sidebar mounts `MarkMessageNotifications`, which calls `markAsRead` → triggers the seen mutation → success callback refetches all 500 notifications
- Added `refetchType: 'none'` so the invalidation marks cached data as stale without an immediate refetch — the optimistic update in `onMutate` already applies the correct cache state

🤖 Generated with [Claude Code](https://claude.com/claude-code)

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
