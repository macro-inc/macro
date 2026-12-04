---
pr: 3469
title: "fix(search): include channel messages in inbox signal search results"
date: 2026-05-21
area: "search"
crates: []
paths:
  - "js/app/packages/app/component/next-soup/filters/predicates.ts"
severity: user-facing
source: backfilled
---

# fix(search): include channel messages in inbox signal search results

[#3469](https://github.com/macro-inc/macro/pull/3469), merged 2026-05-21.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

The inbox/signal client filter combined `signalFilter` and `notDoneFilter`, but `notDoneFilter` looked up notifications by the entity's composite key. `channel_message` entities use a synthetic `channelId:messageId` id while notifications are always stored under the parent channel (`channel@<channelId>`), so the lookup returned `undefined` and the predicate dropped messages the backend had correctly included.

Resolve `channel_message` entities to their parent channel for notification lookups in both `notDoneFilter` and `unreadFilter`.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
