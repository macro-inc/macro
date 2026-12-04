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
source: backfilled
---

# fix(channels): improve sidebar section interactions

[#9393](https://github.com/macro-inc/macro/pull/9393), merged 2026-11-03.

## Symptom

_not recorded_

## Root cause

Sidebar sections need predictable resizing and dragging, clearer smart-section matching, and a compact way to add channels without dragging.

## Fix

- Tighten section spacing, stabilize vertical resizing, and round resize handles.
- Add personal section ordering with drag and keyboard controls, placing All channels last by default without changing its membership.
- Animate section reordering, show card-style drag previews, and reuse Gantt's drag-scroll mechanism.
- Show a not-allowed cursor and explanation over incompatible drop targets, validating shared assignments against channel team identities.
- Add a wider, shorter channel picker and padded, bordered empty-state cards with secondary actions.
- Keep team channels in the built-in list after custom-section assignment, including in bulk notification actions.
- Place reorder grips in the left gutter without shifting names, replace Shared badges with icons in narrow sidebars, and use short tooltips without native-title overlap.
- Show smart-rule matches in a hover/focus preview and keep scope changes reactive.
- Preserve separate creation flows, mobile behavior, and the flag-off sidebar.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/components/drag-drop/create-drag-auto-scroll.test.ts`
- `apps/web/src/components/kanban/kanban-animation-merge.test.ts`
- `apps/web/src/components/kanban/kanban-animation.test.ts`
- `apps/web/src/features/channels-view/components/rail/ChannelFavoriteRows.test.tsx`
- `apps/web/src/features/channels-view/components/rail/ChannelLabelNameDialog.test.tsx`
- `apps/web/src/features/channels-view/components/rail/ChannelsRail.test.tsx`
- `apps/web/src/features/channels-view/components/rail/build-channel-rail-rows.test.ts`
- `apps/web/src/features/channels-view/core/channel-label-eligibility.test.ts`
- `apps/web/src/lib/queries/channel-labels/channel-labels.test.tsx`
- `apps/web/src/lib/queries/soup/transform-utils.test.ts`

## Prior art

_not recorded_
