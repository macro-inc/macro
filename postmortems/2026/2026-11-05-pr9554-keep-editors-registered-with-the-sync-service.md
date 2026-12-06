---
pr: 9554
title: "fix(sync): keep editors registered with the sync service after a reconnect"
date: 2026-11-05
area: "sync"
crates:
  - "collaboration"
paths:
  - "packages/collaboration/src/sync-service/source.ts"
severity: user-facing
source: enriched
---

# fix(sync): keep editors registered with the sync service after a reconnect

[#9554](https://github.com/macro-inc/macro/pull/9554), merged 2026-11-05.

## Symptom

After reconnect, editor changes could lose blame attribution, the editor could be absent from `active_peers`, and its cursor could remain after it left.

## Root cause

The server registered peers per connection, while `SyncServiceSource` sent IDs only at engine startup.

## Fix

`packages/collaboration/src/sync-service/source.ts` remembers registered peer IDs and resends them once initial sync arrives on a replacement connection. It does so before emitting `reconnect` for unsent edits.

## How it was found

A durable-object reproduction showed `active_peers` empty after reconnect even after a subsequent edit was acknowledged.

## Prevention

No new regression test added.

## Prior art

None found.
