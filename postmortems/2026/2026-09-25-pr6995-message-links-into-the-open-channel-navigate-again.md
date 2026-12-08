---
pr: 6995
title: "fix(channels): message links into the open channel navigate again"
date: 2026-09-25
area: "channels"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-channel/component/NewChannelBlockAdapter.tsx"
  - "apps/web/src/features/channel/Channel/ChannelDetail.tsx"
  - "apps/web/src/features/channel/Channel/link.ts"
  - "apps/web/src/features/channel/Channel/tests/channel-detail-navigation.test.tsx"
severity: user-facing
source: enriched
---

# fix(channels): message links into the open channel navigate again

[#6995](https://github.com/macro-inc/macro/pull/6995), merged 2026-09-25.

## Symptom

Clicking a message mention for the channel already open did nothing.

## Root cause

`BlockLink.tsx` used the block orchestrator for same-channel navigation, but `ChannelDetail` did not register an orchestrator handle.

## Fix

Register the handle in `ChannelDetail.tsx` and implement `goToLocationFromParams`. Reuse `toChannelTargetRequest` from `link.ts` for both the detail and legacy block paths.

## How it was found

_not recorded_

## Prevention

`channel-detail-navigation.test.tsx` exercises navigation through the registered handle.

## Prior art

- [#6762](https://github.com/macro-inc/macro/pull/6762): introduced the composable channel detail surface missing the handle.
