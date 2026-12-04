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
source: enriched
---

# fix(channels): keep the message being read in place when a split opens

[#9648](https://github.com/macro-inc/macro/pull/9648), merged 2026-11-12.

## Symptom

Opening a neighboring split could push the channel message being read down as the pane narrowed and text rewrapped.

## Root cause

`ThreadList` compensated height changes for rows wholly above the viewport, leaving the row crossing the top edge uncompensated when its width changed.

## Fix

Track the width used for each measurement in `ThreadList.tsx`. Compensate for width-driven remeasurement of rows starting above the viewport so the visible message stays in place.

## How it was found

The PR body records a local measurement of the message shifting by 96–216 pixels.

## Prevention

The channel `Channel/browser-test` suite exercises the production `ThreadList` during split resizing.

## Prior art

None found.
