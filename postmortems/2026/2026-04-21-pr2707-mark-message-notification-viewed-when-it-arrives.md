---
pr: 2707
title: "fix(channel): mark message notification viewed when it arrives after mount"
date: 2026-04-21
area: "channel"
crates: []
paths:
  - "js/app/packages/notifications/components/MarkMessageNotifications.tsx"
severity: user-facing
source: backfilled
---

# fix(channel): mark message notification viewed when it arrives after mount

[#2707](https://github.com/macro-inc/macro/pull/2707), merged 2026-04-21.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

`MarkMessageNotifications` used `onMount`, which ran exactly once: it looked for a matching notification in the cache and, if missing, fell back to a websocket-only subscription. That fallback never fires for notifications that land in the cache via the subsequent paginated query fetch (cold start / full refresh), so `viewed_at` stayed null until the user reloaded the app.

Switch to `createEffect` with a `marked` guard so the mark-as-read happens as soon as the notification appears in the reactive `notifications()` memo — whether it came from the query or a websocket push.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
