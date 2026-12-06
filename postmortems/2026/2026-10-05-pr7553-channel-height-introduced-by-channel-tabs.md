---
pr: 7553
title: "fix channel height introduced by channel tabs"
date: 2026-10-05
area: "unknown"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-channel/component/NewChannelBlockAdapter.tsx"
  - "apps/web/src/features/channel/Channel/ChannelDetail.tsx"
  - "apps/web/src/features/channel/Channel/ChannelTabs.tsx"
  - "apps/web/src/features/channel/Channel/tests/channel-detail-navigation.test.tsx"
  - "docs/AGENT_GUIDE/channels.md"
severity: user-facing
source: enriched
---

# fix channel height introduced by channel tabs

[#7553](https://github.com/macro-inc/macro/pull/7553), merged 2026-10-05.

## Symptom

Channel tab content could exceed the available height after laying out the channel header.

## Root cause

The tab bar and body did not share a height-constrained layout.

## Fix

Use `ChannelTabLayout` in `NewChannelBlockAdapter.tsx` and `ChannelDetail.tsx`. Size tab content against the remaining height.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/channel/Channel/tests/channel-detail-navigation.test.tsx` checks height after the channel chrome.

## Prior art

None found.
