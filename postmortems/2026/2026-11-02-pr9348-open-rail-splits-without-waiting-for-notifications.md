---
pr: 9348
title: "fix(channels): open rail splits without waiting for notifications"
date: 2026-11-02
area: "channels"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/channel/Channel/channel-actions.ts"
  - "apps/web/src/features/channels-view/components/rail/ChannelsRail.test.tsx"
  - "apps/web/src/features/channels-view/components/rail/ChannelsRail.tsx"
  - "apps/web/src/features/next-soup/actions/entity-action-context.ts"
  - "apps/web/src/features/next-soup/utils.ts"
  - "apps/web/src/features/soup/createSoupEntityActions.test.ts"
  - "apps/web/src/features/soup/createSoupEntityActions.ts"
  - "docs/agent-guide/channels.md"
severity: user-facing
source: enriched
---

# fix(channels): open rail splits without waiting for notifications

[#9348](https://github.com/macro-inc/macro/pull/9348), merged 2026-11-02.

## Symptom

Opening a conversation in a new split from the Chat rail could appear to ignore the click for seconds.

## Root cause

The new-split paths fetched the notification edge before opening, although the split target was already known.

## Fix

Open the split immediately from `ChannelsRail.tsx` or the rail action. Defer notification loading to the later read-marking step.

## How it was found

A measured conversation took 1.3 to 4.3 seconds before opening.

## Prevention

Updated rail opening in `ChannelsRail.test.tsx` and entity action coverage in `createSoupEntityActions.test.ts`.

## Prior art

None found.
