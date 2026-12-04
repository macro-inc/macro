---
pr: 3594
title: "fix(channels): handle soft-delete of top-level messages with replies"
date: 2026-05-27
area: "channels"
crates: []
paths:
  - "js/app/packages/queries/channel/sync.ts"
  - "js/app/packages/queries/channel/tests/sync.test.ts"
severity: user-facing
source: backfilled
---

# fix(channels): handle soft-delete of top-level messages with replies

[#3594](https://github.com/macro-inc/macro/pull/3594), merged 2026-05-27.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

This PR updates the message deletion logic to distinguish between top-level messages with and without replies. Messages with replies are now soft-deleted (marked with `deleted_at`), while messages without replies are completely removed from the cache.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `js/app/packages/queries/channel/tests/sync.test.ts`

## Prior art

_not recorded_
