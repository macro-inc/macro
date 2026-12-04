---
pr: 7658
title: "fix(channels): remove open in other split from options, add split ctx menu"
date: 2026-10-07
area: "channels"
crates:
  - "web"
paths:
  - "apps/web/src/components/app/split-layout/components/SplitHeader.tsx"
  - "apps/web/src/components/app/split-layout/components/SplitHeaderContextMenu.tsx"
  - "apps/web/src/components/view-shell/ViewShell.tsx"
  - "apps/web/src/components/view-shell/ViewSidebar.tsx"
  - "apps/web/src/features/agents-view/components/AgentsSidebar.tsx"
  - "apps/web/src/features/channel/Participants/ChannelParticipantsTab.tsx"
  - "apps/web/src/features/channel/Participants/ParticipantsList.tsx"
  - "apps/web/src/features/channel/Participants/ParticipantsListItem.tsx"
  - "apps/web/src/features/channel/Participants/ParticipantsSearchInput.tsx"
  - "apps/web/src/features/channels-view/components/rail/ChannelRailItems.tsx"
  - "apps/web/src/features/next-soup/actions/entity-action-context.ts"
  - "apps/web/src/features/reviews-view/components/ReviewsList.tsx"
  - "apps/web/src/features/soup/SoupEntityActionsMenu.test.tsx"
  - "apps/web/src/features/soup/createSoupEntityActions.ts"
severity: user-facing
source: enriched
---

# fix(channels): remove open in other split from options, add split ctx menu

[#7658](https://github.com/macro-inc/macro/pull/7658), merged 2026-10-07.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

`SplitHeaderContextMenu.tsx` extracts split actions for both legacy and composable headers. It adds adjacent split creation actions, and the entity menu removes Open in other split.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/soup/SoupEntityActionsMenu.test.tsx` is updated alongside the menu change.

## Prior art

None found.
