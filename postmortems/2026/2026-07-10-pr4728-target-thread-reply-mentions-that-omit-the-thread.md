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
source: enriched
---

# fix(channel): target thread-reply mentions that omit the thread id

[#4728](https://github.com/macro-inc/macro/pull/4728), merged 2026-07-10.

## Symptom

Opening a mention that only specified a reply's message ID did not highlight the reply in its channel thread.

## Root cause

The navigation path in `NewChannelBlockAdapter.tsx` interpreted a message ID without a thread ID as a top-level message.

## Fix

Resolve the parent thread from cached channel messages first. Use `resolveChannelMessage` for an unknown ID, then target the reply in its thread.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
