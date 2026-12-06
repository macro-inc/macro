---
pr: 9611
title: "fix(channels): restore all channels sidebar section"
date: 2026-11-04
area: "channels"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/channels-view/components/rail/ChannelFavoriteRows.test.tsx"
  - "apps/web/src/features/channels-view/components/rail/ChannelsRail.test.tsx"
  - "apps/web/src/features/channels-view/components/rail/build-channel-rail-rows.test.ts"
  - "apps/web/src/features/channels-view/components/rail/next/ExpandedChannelsRail.tsx"
  - "apps/web/src/features/channels-view/components/rail/next/build-channel-rail-rows.ts"
  - "docs/agent-guide/channels.md"
severity: user-facing
source: enriched
---

# fix(channels): restore all channels sidebar section

[#9611](https://github.com/macro-inc/macro/pull/9611), merged 2026-11-04.

## Symptom

Joined public and private channels were absent from a complete browse list in the redesigned sidebar.

## Root cause

The redesigned rail omitted the All channels section and relied on other section membership or search.

## Fix

`build-channel-rail-rows.ts` restores All channels even when a channel also belongs to another section. The rail preserves saved ordering and lets a trailing All channels section use the full scroll area.

## How it was found

_not recorded_

## Prevention

`build-channel-rail-rows.test.ts` and `ChannelsRail.test.tsx` update coverage for section membership and presentation.

## Prior art

None found.
