---
pr: 3431
title: "fix(channels): soft-delete top-level messages with replies instead of removing"
date: 2026-05-21
area: "channels"
crates: []
paths:
  - "js/app/packages/queries/channel/channel-messages.ts"
  - "js/app/packages/queries/channel/message.ts"
  - "js/app/packages/queries/channel/reconcile.ts"
  - "js/app/packages/queries/channel/tests/channel-optimistic.test.ts"
severity: user-facing
source: backfilled
---

# fix(channels): soft-delete top-level messages with replies instead of removing

[#3431](https://github.com/macro-inc/macro/pull/3431), merged 2026-05-21.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

This PR changes how top-level messages with thread replies are handled during optimistic deletion. Instead of completely removing them from the cache, they are now soft-deleted in place by setting a `deleted_at` timestamp, preserving the thread structure. Thread replies themselves are still removed from caches since they don't have a `deleted_at` field in the schema.

https://claude.ai/code/session_01UYssedqZpXDA1jS2hSnraG

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `js/app/packages/queries/channel/tests/channel-optimistic.test.ts`

## Prior art

_not recorded_
