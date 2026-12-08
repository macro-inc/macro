---
pr: 5039
title: "fix(channels): estimate virtual height"
date: 2026-07-20
area: "channels"
crates:
  - "web"
paths:
  - "apps/web/src/features/channel/Channel/ThreadList.tsx"
  - "apps/web/tests/e2e/helpers/scroll-presentation.ts"
  - "apps/web/tests/e2e/local-channel-scroll.spec.ts"
  - "tooling/seed_cli/seed/local_e2e/channel_messages.sql"
severity: user-facing
source: enriched
---

# fix(channels): estimate virtual height

[#5039](https://github.com/macro-inc/macro/pull/5039), merged 2026-07-20.

## Symptom

Channel scrolling could mount too many rows before measurement and show blank gaps during fast scrolling.

## Root cause

`ThreadList` lacked an explicit item-height estimate and used a 64-pixel buffer.

## Fix

`ThreadList.tsx` gives Virtua a 96-pixel initial estimate and increases overscan to 500 pixels. Measured row heights still take over as they become available.

## How it was found

_not recorded_

## Prevention

`local-channel-scroll.spec.ts` removes the reply-heavy mount-count assertion and keeps the bottom-presentation case. Its helper and channel seed are simplified.

## Prior art

- [#5014](https://github.com/macro-inc/macro/pull/5014): Changed the channel list's item estimate to address over-mounting.
