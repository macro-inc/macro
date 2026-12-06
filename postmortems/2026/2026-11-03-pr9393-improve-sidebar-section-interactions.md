---
pr: 9393
title: "fix(channels): improve sidebar section interactions"
date: 2026-11-03
area: "channels"
crates:
  - "web"
paths:
  - ".agents/rules/web/ui.md"
  - "apps/web/AGENTS.md"
  - "apps/web/src/components/app/ItemDragAndDrop.tsx"
  - "apps/web/src/components/drag-drop/create-drag-auto-scroll.test.ts"
  - "apps/web/src/components/drag-drop/create-drag-auto-scroll.ts"
  - "apps/web/src/components/drag-drop/create-layout-animation.ts"
  - "apps/web/src/components/kanban/kanban-animation-merge.test.ts"
  - "apps/web/src/components/kanban/kanban-animation.test.ts"
  - "apps/web/src/components/kanban/kanban-board.tsx"
  - "apps/web/src/features/channels-view/channels-view-context.tsx"
  - "apps/web/src/features/channels-view/components/ConversationsCreateMenu.tsx"
  - "apps/web/src/features/channels-view/components/rail/ChannelFavoriteRows.test.tsx"
  - "apps/web/src/features/channels-view/components/rail/ChannelLabelNameDialog.test.tsx"
  - "apps/web/src/features/channels-view/components/rail/ChannelOption.tsx"
  - "apps/web/src/features/channels-view/components/rail/ChannelsRail.test.tsx"
  - "apps/web/src/features/channels-view/components/rail/ChannelsRail.tsx"
  - "apps/web/src/features/channels-view/components/rail/ChannelsRailContext.ts"
  - "apps/web/src/features/channels-view/components/rail/build-channel-rail-rows.test.ts"
  - "apps/web/src/features/channels-view/components/rail/hooks/useChannelLabelActions.ts"
  - "apps/web/src/features/channels-view/components/rail/hooks/useChannelSectionNotifications.ts"
  - "apps/web/src/features/channels-view/components/rail/next/ChannelLabelRows.tsx"
  - "apps/web/src/features/channels-view/components/rail/next/ChannelSectionDropZone.tsx"
  - "apps/web/src/features/channels-view/components/rail/next/ChannelSectionEmptyState.tsx"
  - "apps/web/src/features/channels-view/components/rail/next/ChannelSectionHeading.tsx"
  - "apps/web/src/features/channels-view/components/rail/next/ExpandedChannelsRail.tsx"
  - "apps/web/src/features/channels-view/components/rail/next/ResizableRailSection.tsx"
  - "apps/web/src/features/channels-view/components/rail/next/SectionChannelsDialog.tsx"
  - "apps/web/src/features/channels-view/components/rail/next/SectionDialog.tsx"
  - "apps/web/src/features/channels-view/components/rail/next/build-channel-rail-rows.ts"
  - "apps/web/src/features/channels-view/components/rail/next/useSectionReorder.ts"
  - "apps/web/src/features/channels-view/core/channel-label-eligibility.test.ts"
  - "apps/web/src/features/channels-view/core/channel-label-eligibility.ts"
  - "apps/web/src/features/channels-view/persistence.ts"
  - "apps/web/src/features/channels-view/queries/channel-list-search-pool.ts"
  - "apps/web/src/features/channels-view/types.ts"
  - "apps/web/src/features/entity/types/entity.ts"
  - "apps/web/src/lib/i18n/locales/en/channel-sections.ts"
  - "apps/web/src/lib/queries/channel-labels/channel-labels.test.tsx"
  - "apps/web/src/lib/queries/channel-labels/channel-labels.ts"
  - "apps/web/src/lib/queries/channel/keys.ts"
  - "apps/web/src/lib/queries/soup/transform-utils.test.ts"
  - "apps/web/src/lib/queries/soup/transform-utils.ts"
  - "docs/agent-guide/channels.md"
severity: user-facing
source: enriched
---

# fix(channels): improve sidebar section interactions

[#9393](https://github.com/macro-inc/macro/pull/9393), merged 2026-11-03.

## Symptom

Chat sidebar sections were difficult to resize and reorder, and shared sections could present incompatible channel drop targets.

## Root cause

The rail lacked persisted personal section ordering and did not consistently account for scroll during resize or team identity during assignment.

## Fix

Add personal ordering, keyboard and drag controls, animated previews, and vertical drag scrolling. Use team identity to validate shared section assignments and add a compact channel picker.

## How it was found

_not recorded_

## Prevention

`channels-view/components/rail/ChannelsRail.test.tsx`, `core/channel-label-eligibility.test.ts`, and `components/drag-drop/create-drag-auto-scroll.test.ts` cover interactions, assignment eligibility, and scroll behavior.

## Prior art

None found.
