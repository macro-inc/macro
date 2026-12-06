---
pr: 4750
title: "fix(call): start call button"
date: 2026-07-13
area: "call"
crates:
  - "web"
paths:
  - "apps/web/src/features/next-soup/soup-view/NewCallButton.test.tsx"
  - "apps/web/src/features/next-soup/soup-view/NewCallButton.tsx"
severity: user-facing
source: enriched
---

# fix(call): start call button

[#4750](https://github.com/macro-inc/macro/pull/4750), merged 2026-07-13.

## Symptom

Start Call routed the user to a channel split to join the call.

## Root cause

`NewCallButton` used `replaceSplit` with a channel route and `join_call` parameter.

## Fix

`apps/web/src/features/next-soup/soup-view/NewCallButton.tsx` awaits `joinChannelCall(channelId)` directly. Starting the call no longer depends on a split replacement.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/next-soup/soup-view/NewCallButton.test.tsx` checks that selecting a channel and pressing Start Call invokes the join helper with that channel.

## Prior art

None found.
