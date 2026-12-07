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
source: enriched
---

# fix(channels): soft-delete top-level messages with replies instead of removing

[#3431](https://github.com/macro-inc/macro/pull/3431), merged 2026-05-21.

## Symptom

Optimistically deleting a top-level channel message could remove the entry point to its replies.

## Root cause

The optimistic path removed the top-level message from the cache without checking for replies.

## Fix

For a top-level message with replies, set `deleted_at` in the cached message instead of removing it. The channel queries update pagination and by-ID caches, while reply deletion still removes the reply entries.

## How it was found

_not recorded_

## Prevention

Added a case for soft-deleting top-level messages with replies in `queries/channel/tests/channel-optimistic.test.ts`.

## Prior art

- [#2814](https://github.com/macro-inc/macro/pull/2814): Addressed a separate optimistic update problem in the paginated channel cache.
