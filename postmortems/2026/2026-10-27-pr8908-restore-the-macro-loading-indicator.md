---
pr: 8908
title: "fix(channels): restore the Macro loading indicator"
date: 2026-10-27
area: "channels"
crates:
  - "web"
paths:
  - ".agents/rules/web/ui.md"
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/channel/Channel/ChannelLoading.tsx"
  - "docs/agent-guide/channels.md"
severity: user-facing
source: backfilled
---

# fix(channels): restore the Macro loading indicator

[#8908](https://github.com/macro-inc/macro/pull/8908), merged 2026-10-27.

## Symptom

_not recorded_

## Root cause

The channel loading state displayed message-shaped skeletons in the middle of the viewport, where the eventual messages may not appear.

## Fix

- Restore the shared three-block Macro loading animation across channel loading boundaries.
- Preserve the accessible loading status, mobile chrome insets, and message-target navigation gates.
- Require skeleton placeholders to match the final content geometry and update the channel walkthrough.

[Before/after browser proof](https://gab-dev.tail90e751.ts.net/channel-loader/) renders the actual shared channel fallback with app styles at phone size.

| Before | After |
| --- | --- |
|  |  |

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
