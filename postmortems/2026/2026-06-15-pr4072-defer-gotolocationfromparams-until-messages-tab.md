---
pr: 4072
title: "fix(channel): defer goToLocationFromParams until messages tab is ready"
date: 2026-06-15
area: "channel"
crates: []
paths:
  - "js/app/packages/block-channel/component/NewChannelBlockAdapter.tsx"
  - "js/app/packages/core/orchestrator.tsx"
severity: user-facing
source: backfilled
---

# fix(channel): defer goToLocationFromParams until messages tab is ready

[#4072](https://github.com/macro-inc/macro/pull/4072), merged 2026-06-15.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

The channel's `goToLocationFromParams` was silently dropped when called before the Messages tab mounted (`messagesChannelHandle.current` unset) — e.g. immediately after a split opens — which forced a second click to reach the target message. It now stashes the target and flushes it in `onChannelReady`, so a single navigation lands on the message regardless of mount timing. This is the block-layer root cause behind the two-click reference/notification/mention navigation; callers no longer need to pre-seed params into the open call for correctness. Verified in-app: a reference click opens the channel and lands on the highlighted target message in one click even without the caller-side change.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
