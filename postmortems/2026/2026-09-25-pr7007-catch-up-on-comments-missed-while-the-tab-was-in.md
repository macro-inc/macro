---
pr: 7007
title: "fix(comments): catch up on comments missed while the tab was in the background"
date: 2026-09-25
area: "comments"
crates:
  - "web"
paths:
  - "apps/web/src/lib/queries/messages/tests/subscription.test.ts"
  - "apps/web/src/lib/service-clients/service-connection/client.ts"
  - "apps/web/src/routes/Root.tsx"
severity: user-facing
source: backfilled
---

# fix(comments): catch up on comments missed while the tab was in the background

[#7007](https://github.com/macro-inc/macro/pull/7007), merged 2026-09-25.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Each tracked entity now records when the tab last opened or pinged it. A new `useRefreshTrackedEntitiesOnFocus`, mounted next to `useReopenTrackedEntitiesOnReconnect` in `Root.tsx`, pings every tracked entity as soon as the tab regains focus. When the last ping is older than the gateway's window, it also runs the entity's refresh callbacks, the same catch-up a reconnect runs; for message parents that is the timeline's incremental catch-up fetch.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/queries/messages/tests/subscription.test.ts`

## Prior art

_not recorded_
