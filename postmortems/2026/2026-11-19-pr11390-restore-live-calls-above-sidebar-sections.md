---
pr: 11390
title: "fix(channels): restore live calls above sidebar sections"
date: 2026-11-19
area: "channels"
crates:
  - "web"
paths:
  - ".agents/skills/run-ci/SKILL.md"
  - "apps/web/src/features/channels-view/components/rail/ChannelsRail.test.tsx"
  - "apps/web/src/features/channels-view/components/rail/ExpandedChannelsRail.tsx"
  - "apps/web/src/features/channels-view/components/rail/next/ExpandedChannelsRail.tsx"
  - "docs/agent-guide/calls.md"
  - "docs/agent-guide/channels.md"
severity: user-facing
source: backfilled
---

# fix(channels): restore live calls above sidebar sections

[#11390](https://github.com/macro-inc/macro/pull/11390), merged 2026-11-19.

## Symptom

_not recorded_

## Root cause

Live calls stopped appearing above the Chat sidebar after
8e445145709b6043fae998f9d9b7b0b2ee6e72ad (#10177). `git log -S
'ChannelsLiveCallsSidebar'` identifies the removal of the import and mount
from both desktop renderers. The section redesign (#10180) was not the
removal.

## Fix

Mount the existing `ChannelsLiveCallsSidebar` below each desktop header,
outside the conversation tree. Reuse its active-call queries, websocket
cache updates, shared rows, and join/dismiss actions without new state or
backend changes.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/channels-view/components/rail/ChannelsRail.test.tsx`

## Prior art

_not recorded_
