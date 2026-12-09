---
pr: 10917
title: "fix(channels): show all favorites in mobile sections"
date: 2026-11-16
area: "channels"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/channels-view/channels-view.test.tsx"
  - "apps/web/src/features/channels-view/channels-view.tsx"
  - "apps/web/src/features/channels-view/components/ChannelPins.tsx"
  - "apps/web/src/features/channels-view/components/ChannelsMobileView.tsx"
  - "docs/agent-guide/channels.md"
severity: user-facing
source: enriched
---

# fix(channels): show all favorites in mobile sections

[#10917](https://github.com/macro-inc/macro/pull/10917), merged 2026-11-16.

## Symptom

The sectioned mobile Chat view omitted favorites after the first six, even though its
row could scroll horizontally.

## Root cause

 `MobileChannelsList` capped the shared input list before either mobile layout rendered
it.

## Fix

`apps/web/src/features/channels-view/channels-view.tsx` passes all loaded favorites in
saved order. `components/ChannelPins.tsx` keeps the cap on the legacy grid only.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/channels-view/channels-view.test.tsx` covers both layouts,
ordering, and channel metadata that loads later.

## Prior art

None found.
