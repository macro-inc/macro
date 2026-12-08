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
source: enriched
---

# fix(ios): invalidate queries on websocket reconnect

[#4821](https://github.com/macro-inc/macro/pull/4821), merged 2026-07-14.

## Symptom

Messages sent while an iOS client was disconnected could remain missing after websocket reconnect.

## Root cause

The client's cached queries had no general reconnect invalidation path to recover updates missed while offline.

## Fix

`invalidate-on-reconnect.ts` registers a reconnect effect that invalidates cached queries and refetches active ones. `Root.tsx` enables it for iOS.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
