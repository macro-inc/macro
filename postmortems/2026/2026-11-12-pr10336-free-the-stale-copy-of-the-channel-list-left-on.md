---
pr: 10336
title: "fix(queries): free the stale copy of the channel list left on disk"
date: 2026-11-12
area: "queries"
crates:
  - "web"
paths:
  - "apps/web/src/lib/queries/persistence-scopes.test.ts"
  - "apps/web/src/lib/queries/persistence-scopes.ts"
severity: user-facing
source: backfilled
---

# fix(queries): free the stale copy of the channel list left on disk

[#10336](https://github.com/macro-inc/macro/pull/10336), merged 2026-11-12.

## Symptom

_not recorded_

## Root cause

Installed apps carry a dead copy of the channel list on disk. The channel
list and channel activity queries used to be persisted under keys that did
not name the account. Those records are never restored, and a persisted
record is only removed when a query with its hash expires, so once no query
used the old keys nothing could delete them.

On a large account the stale list held 13,857 channels, about 38 MB, sitting
beside the current copy.

## Fix

- `lib/queries/persistence-scopes.ts`: when the channel persistence store is
  created, remove the two hashes that have no account in their key.
- `persistence-scopes.test.ts`: the old records go and an account-scoped
  record stays. It fails on the old code.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/queries/persistence-scopes.test.ts`

## Prior art

_not recorded_
