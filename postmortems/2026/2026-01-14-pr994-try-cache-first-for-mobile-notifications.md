---
pr: 994
title: "fix: try cache first for mobile notifications"
date: 2026-01-14
area: "repo"
crates: []
paths:
  - "js/app/packages/notifications/components/NotificationRoute.tsx"
  - "js/app/packages/notifications/notification-navigation.ts"
severity: user-facing
source: enriched
---

# fix: try cache first for mobile notifications

[#994](https://github.com/macro-inc/macro/pull/994), merged 2026-01-14.

## Symptom

Opening a mobile notification fetched it from the server even when that ID was already in the notification source.

## Root cause

In `notifications/notification-navigation.ts`, `openNotificationFromId` had no access to the in-memory notification source.

## Fix

Pass the global notification source from `NotificationRoute.tsx`. Look up the ID there first, validate and open a cached notification if present, and fetch on a cache miss.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
