---
pr: 2605
title: "fix(notifications): stop refetching all notifications on mark-as-read"
date: 2026-04-15
area: "notifications"
crates: []
paths:
  - "js/app/packages/queries/notification/user-notifications.ts"
severity: user-facing
source: enriched
---

# fix(notifications): stop refetching all notifications on mark-as-read

[#2605](https://github.com/macro-inc/macro/pull/2605), merged 2026-04-15.

## Symptom

Opening a channel from the sidebar could fetch the full notification list again after marking a message read.

## Root cause

In `js/app/packages/queries/notification/user-notifications.ts`, `notificationsMutationSuccessCallback` used the default active-query refetch behavior when invalidating notification queries.

## Fix

Set `refetchType` to `none` for the invalidation. The optimistic mutation continues to update the read state immediately.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
