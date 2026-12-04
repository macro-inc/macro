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
source: backfilled
---

# fix(channels): stop DM expand from shrinking the Channels section

[#8316](https://github.com/macro-inc/macro/pull/8316), merged 2026-10-20.

## Symptom

_not recorded_

## Root cause

Expanding the DM list in the channels rail caused a small re-layout of the Channels section above it.

Two open `half` sections used `max-h: calc(50% - 0.375rem)`. With the `1.5rem` section gap that overflows the column by 12px, so when DMs expanded flex shrunk Channels.

## Fix

Cap each `half` section at `calc((100% - var(--sidebar-section-gap)) / 2)` so two open halves fit exactly: `2 * ((100% - gap) / 2) + gap = 100%`.

## How it was found

_not recorded_

## Prevention

- Reproduced from screenshots with long Channels + long DMs lists.
- CSS cap alone stops the sibling shrink; CollapseTransition left unchanged.


<div><a href="https://cursor.com/agents/bc-4af3f7d0-76fb-4587-a078-ec5d8992cd0b?cursor_ref=pr_footer&cursor_cta=open_in_web"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-web-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-web-light.png"></picture></a>&nbsp;<a href="https://cursor.com/background-agent?bcId=bc-4af3f7d0-76fb-4587-a078-ec5d8992cd0b&cursor_ref=pr_footer&cursor_cta=open_in_cursor"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-cursor-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-cursor-light.png"></picture></a>&nbsp;</div>

## Prior art

_not recorded_
