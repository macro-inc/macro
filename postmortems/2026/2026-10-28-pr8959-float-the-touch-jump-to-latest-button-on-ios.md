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
source: backfilled
---

# fix(channels): float the touch jump-to-latest button on iOS

[#8959](https://github.com/macro-inc/macro/pull/8959), merged 2026-10-28.

## Symptom

_not recorded_

## Root cause

In the iOS app, the touch **Jump to latest** button from #8773 doesn't show up as a round button at the bottom right, above the composer. Instead it renders as a full-width pill tucked behind the composer, with its arrow clipped at the left edge of the screen.

The island carried `absolute` itself. The iOS-only press styles in `index.css` (`html[data-platform='ios'][data-touch-device='true'] :is(…[data-mobile-dock-island]…)`) set `position: relative` on every dock island. That rule is unlayered, so it beats every Tailwind utility, `absolute` included. The island dropped back into normal flow at full width, and its `right`/`bottom` offsets only nudged it up and to the left. Android, desktop, and Chrome touch emulation never apply those styles, which is why it only breaks on iOS.

## Fix

- `ScrollToBottomOverlay`: a plain wrapper `div` now owns the absolute placement (right gutter, float-region height + 12px). The island keeps the `position: relative` its press layers need.
- `MobileDockIsland`: the doc comment now says floating islands must be positioned from a wrapper, and why.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
