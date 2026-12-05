---
pr: 8959
title: "fix(channels): float the touch jump-to-latest button on iOS"
date: 2026-10-28
area: "channels"
crates:
  - "web"
paths:
  - "apps/web/src/components/app/mobile/MobileDockIsland.tsx"
  - "apps/web/src/features/channel/Channel/ScrollToBottomOverlay.tsx"
severity: user-facing
source: enriched
---

# fix(channels): float the touch jump-to-latest button on iOS

[#8959](https://github.com/macro-inc/macro/pull/8959), merged 2026-10-28.

## Symptom

On iOS, the touch Jump to Latest control rendered as a full-width pill behind the composer with its arrow clipped.

## Root cause

The iOS dock island press rule in `index.css` set `position: relative` outside a layer, overriding the island's absolute-positioning utility.

## Fix

`ScrollToBottomOverlay.tsx` moves the placement to a plain absolute-positioned wrapper. `MobileDockIsland.tsx` documents that the inner island remains relative for press styling.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#8773](https://github.com/macro-inc/macro/pull/8773): Added the touch Jump to Latest control that exhibited the iOS layout issue.
