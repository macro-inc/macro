---
pr: 4821
title: "fix(ios): invalidate queries on websocket reconnect"
date: 2026-07-14
area: "ios"
crates:
  - "web"
paths:
  - "apps/web/src/lib/queries/invalidate-on-reconnect.ts"
  - "apps/web/src/lib/tauri/PushNotification.tsx"
  - "apps/web/src/routes/Root.tsx"
severity: user-facing
source: backfilled
---

# fix(ios): invalidate queries on websocket reconnect

[#4821](https://github.com/macro-inc/macro/pull/4821), merged 2026-07-14.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

If you get disconnected from web socket, and then reconnect, any messages that were sent to you in the interim are, currently, simply gone. Here we implement a quick & dirty recovery mechanism: whenever websocket disconnects, we invalidate all queries. This marks all cached queries as stale and forces any active (i.e. currently mounted) queries to refetch in the background.

Currently this behavior is gated to the ios app only (though we also have no recovery mechanism on desktop, or on mobile web).

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
