---
pr: 2538
title: "fix(sync): use remote DSS for sync permission tokens in local dev"
date: 2026-04-13
area: "sync"
crates: []
paths:
  - "js/app/packages/core/constant/servers.ts"
  - "js/app/packages/service-clients/service-storage/client.ts"
severity: user-facing
source: backfilled
---

# fix(sync): use remote DSS for sync permission tokens in local dev

[#2538](https://github.com/macro-inc/macro/pull/2538), merged 2026-04-13.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

- When running DSS locally against the remote sync service, markdown documents failed to load because permission tokens were signed with the local JWT secret which doesn't match the remote sync service's secret
- Sync-related permission token requests now always route through the remote DSS when the sync service is remote, ensuring JWT signatures match
- Added `SYNC_PERMISSION_TOKEN_DSS_HOST` constant that correctly resolves the remote DSS URL (working around `selectLocalServers()` mutating `serverHostRemote` in-place)


🤖 Generated with [Claude Code](https://claude.com/claude-code)

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
