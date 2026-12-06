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
source: enriched
---

# fix(sync): use remote DSS for sync permission tokens in local dev

[#2538](https://github.com/macro-inc/macro/pull/2538), merged 2026-04-13.

## Symptom

Markdown documents could fail to load in local development when document storage was local and sync was remote.

## Root cause

The storage client requested sync permission tokens from local DSS, whose signing secret differed from remote sync. `selectLocalServers` also mutated the remote host map used for host selection.

## Fix

Copy the remote host map in `servers.ts` before applying local overrides and derive `SYNC_PERMISSION_TOKEN_DSS_HOST` from the selected sync host. Use that host for permission token requests in `service-storage/client.ts`.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
