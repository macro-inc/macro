---
pr: 4268
title: "fix(notifications): notifications status/list remain stale on stale tab"
date: 2026-06-22
area: "notifications"
crates: []
paths:
  - "js/app/packages/queries/notification/user-notifications.ts"
  - "js/app/packages/service-clients/service-connection/websocket.ts"
  - "js/app/packages/service-clients/service-storage/websocket.ts"
severity: user-facing
source: enriched
---

# fix(notifications): notifications status/list remain stale on stale tab

[#4268](https://github.com/macro-inc/macro/pull/4268), merged 2026-06-22.

## Symptom

Returning to a stale browser tab could leave notification status and the list out of date.

## Root cause

`useUserNotificationsQuery` did not always refetch on focus, and websocket reconnect could wait for timers throttled in the background.

## Fix

`user-notifications.ts` always refetches on window focus. The service-connection websocket checks for a disconnected socket immediately when the tab becomes visible or the browser regains connectivity.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
