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
source: enriched
---

# fix(queries): free the stale copy of the channel list left on disk

[#10336](https://github.com/macro-inc/macro/pull/10336), merged 2026-11-12.

## Symptom

Installed clients could retain a large unused channel list on disk.

## Root cause

Old channel list and activity keys lacked an account component. The persistence store had no live query with those hashes to expire them.

## Fix

Delete the two legacy hashes when creating the channels store in `persistence-scopes.ts`. The current account-scoped store continues to persist new results.

## How it was found

A large account's unused persisted list held about 38 MB.

## Prevention

Added legacy key cleanup coverage in `persistence-scopes.test.ts`.

## Prior art

None found.
