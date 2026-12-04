---
pr: 10254
title: "fix(cache): prevent tab freezes when resuming the cache"
date: 2026-11-10
area: "cache"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/lib/graphql-cache/host/worker-host.test.ts"
  - "apps/web/src/lib/graphql-cache/host/worker-host.ts"
severity: user-facing
source: backfilled
---

# fix(cache): prevent tab freezes when resuming the cache

[#10254](https://github.com/macro-inc/macro/pull/10254), merged 2026-11-10.

## Symptom

_not recorded_

## Root cause

Returning to a backgrounded browser tab can freeze the page when cache worker replacement notifies contact observers. Resubscribing during notification extends the live subscriber Set iteration indefinitely.

## Fix

- Snapshot generation subscribers before dispatch and skip listeners removed during notification.
- Apply the same dispatch to replacement, storage reset, and resume notifications.
- Add a bounded resubscription regression and document the callback contract.

Created with Codex.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/graphql-cache/host/worker-host.test.ts`

## Prior art

_not recorded_
