---
pr: 6247
title: "fix(channels): fix pin to bottom"
date: 2026-09-08
area: "channels"
crates:
  - "web"
paths:
  - "apps/web/src/features/channel/Channel/ThreadList.tsx"
  - "apps/web/src/features/channel/Channel/constants.ts"
  - "apps/web/src/features/channel/docs/sticky-scrolling.md"
  - "apps/web/tests/e2e/local-channel-send-scroll.spec.ts"
  - "docs/AGENT_GUIDE/channels.md"
severity: user-facing
source: enriched
---

# fix(channels): fix pin to bottom

[#6247](https://github.com/macro-inc/macro/pull/6247), merged 2026-09-08.

## Symptom

The channel view could bounce away from the bottom between sends or while the composer resized.

## Root cause

`ThreadList.tsx` deferred geometry updates to an animation frame, and the end-tolerance checks used a wider near-bottom threshold.

## Fix

The thread list measures rows and composer changes before paint and uses a one-pixel end tolerance. Sticky scrolling preserves the bottom position while the acknowledged message replaces the optimistic row.

## How it was found

_not recorded_

## Prevention

`apps/web/tests/e2e/local-channel-send-scroll.spec.ts` covers scrolling during consecutive sends.

## Prior art

None found.
