---
pr: 4728
title: "fix(channel): target thread-reply mentions that omit the thread id"
date: 2026-07-10
area: "channel"
crates: []
paths:
  - "js/app/packages/block-channel/component/NewChannelBlockAdapter.tsx"
  - "js/app/packages/queries/channel/channel-messages.ts"
  - "js/app/packages/queries/channel/keys.ts"
  - "js/app/packages/service-clients/service-storage/client.ts"
severity: user-facing
source: backfilled
---

# fix(channel): target thread-reply mentions that omit the thread id

[#4728](https://github.com/macro-inc/macro/pull/4728), merged 2026-07-10.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

A mention or link to a thread reply may carry only `channel_message_id` (the reply) without `channel_thread_id`, so `goToLocationFromParams` treated it as a top-level message that never loads and the reply was never highlighted; navigation now resolves a bare message id to its channel/thread position and targets the reply within its parent thread. Resolution is cache-first, so the common inbox-row click on an already-open channel highlights with no network roundtrip and only a genuinely unknown id (an old mention opening a cold channel) hits `resolveChannelMessage`.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
