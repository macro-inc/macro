---
pr: 8316
title: "fix(channels): stop DM expand from shrinking the Channels section"
date: 2026-10-20
area: "channels"
crates:
  - "web"
paths:
  - "apps/web/src/features/channels-view/components/rail/ChannelsRailSection.tsx"
severity: user-facing
source: enriched
---

# fix(channels): stop DM expand from shrinking the Channels section

[#8316](https://github.com/macro-inc/macro/pull/8316), merged 2026-10-20.

## Symptom

Expanding the DM list moved or shrank the Channels section above it.

## Root cause

Two half-height sections in `ChannelsRailSection.tsx` reserved too little space for the rail's gap and overflowed the column together.

## Fix

Subtract the full gap before halving the available height. Both sections now fit with their shared gap.

## How it was found

Screenshots reproduced the shift with long lists in both sections.

## Prevention

No new regression test added.

## Prior art

None found.
