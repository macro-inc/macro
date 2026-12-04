---
pr: 6430
title: "fix: shift clicking items on new views doesn't work as expected"
date: 2026-09-15
area: "repo"
crates:
  - "web"
paths:
  - "apps/web/src/features/agents-view/components/AgentsSidebar.tsx"
  - "apps/web/src/features/agents-view/views/AgentsView.tsx"
  - "apps/web/src/features/channels-view/components/rail/ChannelRailItems.tsx"
  - "apps/web/src/features/channels-view/components/rail/ChannelsRail.tsx"
  - "apps/web/src/features/channels-view/components/rail/ChannelsRailContext.ts"
  - "apps/web/src/features/channels-view/components/rail/ExpandedChannelsRail.tsx"
  - "apps/web/src/features/channels-view/components/rail/SlimChannelsRail.tsx"
  - "docs/AGENT_GUIDE/ai-chat.md"
  - "docs/AGENT_GUIDE/channels.md"
  - "docs/AGENT_GUIDE/surfaces.md"
severity: user-facing
source: enriched
---

# fix: shift clicking items on new views doesn't work as expected

[#6430](https://github.com/macro-inc/macro/pull/6430), merged 2026-09-15.

## Symptom

Shift-clicking a conversation in the new Agents and Channels views could open it in the current split.

## Root cause

Sidebar and rail callbacks dropped the triggering mouse event before activation, so the open handler could not see the Shift modifier.

## Fix

`AgentsSidebar.tsx` forwards the click to `AgentsView.tsx`, which opens a new split for Shift-click. The channel rail forwards event metadata from `ChannelRailItems.tsx` through `ChannelsRail.tsx` for the same navigation behavior.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
