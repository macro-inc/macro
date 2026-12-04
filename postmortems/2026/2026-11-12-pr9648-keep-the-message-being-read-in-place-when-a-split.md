---
pr: 9648
title: "fix(channels): keep the message being read in place when a split opens"
date: 2026-11-12
area: "channels"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/channel/Channel/ThreadList.tsx"
  - "apps/web/src/features/channel/Channel/browser-test/fixture.tsx"
  - "apps/web/src/features/channel/Channel/browser-test/index.html"
  - "apps/web/src/features/channel/Channel/browser-test/playwright.config.ts"
  - "apps/web/src/features/channel/Channel/browser-test/thread-list.browser.e2e.ts"
  - "apps/web/src/features/channel/Channel/browser-test/vite.config.ts"
  - "apps/web/src/features/channel/docs/sticky-scrolling.md"
severity: user-facing
source: backfilled
---

# fix(channels): keep the message being read in place when a split opens

[#9648](https://github.com/macro-inc/macro/pull/9648), merged 2026-11-12.

## Symptom

_not recorded_

## Root cause

Opening an agent session from a Magic Chip's **Open session** (or opening anything in a new split beside a channel) narrows the channel pane, so every message rewraps. The virtualizer only compensated remeasured rows that sit entirely above the viewport. The row spanning the top edge grew without compensation and pushed the message being read down: 96–216 px in a local run, bouncing through the split's open animation. Only the first open moved the channel, because later opens reuse the split and keep its width.

## Fix

- `ThreadList` remembers the width each row was measured at. A row remeasured at a different width is compensated whenever it starts above the viewport, the same way a first measurement already is. The first message starting in view keeps its position on every frame. This also covers rows measured at the old width that remount later as you scroll up, and row sizes restored from a scroll snapshot (whose width is unknown) when the channel reopens at another width.
- The resize predicate now applies on every engine. WebKit keeps its existing gesture-safe backward-scroll compensation; other engines keep the core's default.
- A new backend-free Playwright suite over the production list (`src/features/channel/Channel/browser-test`) narrows and widens the pane while reading history, reopens the channel from its snapshot at another width, scrolls up through rows measured at the old width, and stays pinned to the latest message. The narrow/widen and reopen tests fail on main by 72 px.
- Updated `sticky-scrolling.md` and `apps/web/AGENTS.md`.

The anchor is the first message whose top is in view, matching how the list already anchors prepends and late image loads.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/channel/Channel/browser-test/fixture.tsx`
- `apps/web/src/features/channel/Channel/browser-test/index.html`
- `apps/web/src/features/channel/Channel/browser-test/playwright.config.ts`
- `apps/web/src/features/channel/Channel/browser-test/thread-list.browser.e2e.ts`
- `apps/web/src/features/channel/Channel/browser-test/vite.config.ts`

## Prior art

_not recorded_
