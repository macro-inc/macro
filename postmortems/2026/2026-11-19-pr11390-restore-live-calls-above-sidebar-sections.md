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
source: enriched
---

# fix(channels): restore live calls above sidebar sections

[#11390](https://github.com/macro-inc/macro/pull/11390), merged 2026-11-19.

## Symptom

Live calls stopped appearing above the desktop Chat sidebar.

## Root cause

Both desktop rail renderers stopped mounting `ChannelsLiveCallsSidebar`.

## Fix

The rail mounts the existing component beneath both desktop headers, including while searching. It reuses the current live-call list and its join and dismiss actions.

## How it was found

History search identified #10177 as the change that removed both mounts.

## Prevention

`apps/web/src/features/channels-view/components/rail/ChannelsRail.test.tsx` checks both desktop variants.

## Prior art

- [#10177](https://github.com/macro-inc/macro/pull/10177): Removed the live-call sidebar mounts restored here.
