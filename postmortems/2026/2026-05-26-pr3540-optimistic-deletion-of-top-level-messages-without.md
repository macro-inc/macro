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
source: enriched
---

# fix(channels): optimistic deletion of top-level messages without replies

[#3540](https://github.com/macro-inc/macro/pull/3540), merged 2026-05-26.

## Symptom

Deleting a top-level channel message with no replies left a deleted-message placeholder while the optimistic update was visible.

## Root cause

`optimisticDeleteChannelMessage` in `queries/channel/message.ts` soft-deleted all top-level messages without checking their cached reply counts.

## Fix

`topLevelMessageHasReplies` reads the reply count from the paginated and by-ID caches. The optimistic mutation keeps a placeholder only for a parent with replies and records the removed message for rollback when it can remove the entry entirely.

## How it was found

_not recorded_

## Prevention

`js/app/packages/queries/channel/tests/channel-optimistic.test.ts` verifies optimistic removal and restoration of a parent without replies and updates the fixture for the soft-delete case.

## Prior art

- [#3431](https://github.com/macro-inc/macro/pull/3431): Earlier change to keep deleted parents with replies in the channel cache.
