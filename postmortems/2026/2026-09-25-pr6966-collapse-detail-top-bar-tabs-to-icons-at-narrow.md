---
pr: 6966
title: "fix(channels): collapse detail top bar tabs to icons at narrow widths"
date: 2026-09-25
area: "channels"
crates:
  - "web"
paths:
  - "apps/web/src/components/app/split-layout/layoutUtils.ts"
  - "apps/web/src/features/block-channel/component/NewChannelBlockAdapter.tsx"
  - "apps/web/src/features/block-channel/component/Top.tsx"
  - "apps/web/src/features/channel/Channel/ChannelDetail.tsx"
  - "apps/web/src/features/channel/Channel/channel-tab-icons.tsx"
  - "apps/web/src/features/inbox-view/components/InboxEntityDetailRouteView.tsx"
severity: user-facing
source: enriched
---

# fix(channels): collapse detail top bar tabs to icons at narrow widths

[#6966](https://github.com/macro-inc/macro/pull/6966), merged 2026-09-25.

## Symptom

Channel detail tab labels overflowed narrow panes.

## Root cause

The shared `ChannelDetail` tabs rendered directly into the view's top bar. The existing tab collapse controller measured the legacy split header only.

## Fix

Give `ChannelDetailTopBar` its own overflow sensor and collapse controller, and register tabs to switch to icons as space runs out. Reuse that top bar for the inbox detail route.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#6762](https://github.com/macro-inc/macro/pull/6762): Moved channel detail tabs into the shared top bar where split-header collapse no longer applied.
