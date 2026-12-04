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
source: enriched
---

# fix(channels): handle soft-delete of top-level messages with replies

[#3594](https://github.com/macro-inc/macro/pull/3594), merged 2026-05-27.

## Symptom

A channel delete event from another client could remove a top-level message with replies from the local cache.

## Root cause

`handleCommsMessage` in `queries/channel/sync.ts` removed every deleted message from its target caches, regardless of cached reply count.

## Fix

The event handler uses `topLevelMessageHasReplies` to keep a top-level parent with replies and mark its `deleted_at`. Other deleted messages are removed from the caches.

## How it was found

_not recorded_

## Prevention

`js/app/packages/queries/channel/tests/sync.test.ts` exercises external delete events for parents with and without replies.

## Prior art

- [#2188](https://github.com/macro-inc/macro/pull/2188): Earlier handling of incoming deleted-message updates.
