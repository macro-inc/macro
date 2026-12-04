---
pr: 3540
title: "fix(channels): optimistic deletion of top-level messages without replies"
date: 2026-05-26
area: "channels"
crates: []
paths:
  - "js/app/packages/queries/channel/message.ts"
  - "js/app/packages/queries/channel/reconcile.ts"
  - "js/app/packages/queries/channel/tests/channel-optimistic.test.ts"
severity: user-facing
source: backfilled
---

# fix(channels): optimistic deletion of top-level messages without replies

[#3540](https://github.com/macro-inc/macro/pull/3540), merged 2026-05-26.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

This PR updates the optimistic message deletion logic to properly handle top-level messages based on whether they have thread replies. Messages with replies are soft-deleted (preserving the thread), while messages without replies are completely removed from the cache.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `js/app/packages/queries/channel/tests/channel-optimistic.test.ts`

## Prior art

_not recorded_
