---
pr: 6698
title: "fix(web): move inline detail content ownership to Split Manager"
date: 2026-09-23
area: "web"
crates:
  - "web"
paths:
  - "apps/web/src/components/app/app-sidebar/sidebar.tsx"
  - "apps/web/src/components/app/createPreviewSelectionGuard.test.tsx"
  - "apps/web/src/components/app/createPreviewSelectionGuard.ts"
  - "apps/web/src/components/app/split-layout/components/PopoverSplitRenderer.tsx"
  - "apps/web/src/components/app/split-layout/components/SplitHeader.tsx"
  - "apps/web/src/components/app/split-layout/contentInstanceRegistry.ts"
  - "apps/web/src/components/app/split-layout/history.ts"
  - "apps/web/src/components/app/split-layout/layout.ts"
  - "apps/web/src/components/app/split-layout/layoutManager.ts"
  - "apps/web/src/components/app/split-layout/layoutUtils.ts"
  - "apps/web/src/components/app/split-layout/mobile/createMobileSwipeLayout.ts"
  - "apps/web/src/components/app/split-layout/tests/layoutHistory.test.ts"
  - "apps/web/src/components/app/split-layout/tests/layoutManager.test.ts"
  - "apps/web/src/components/app/split-layout/tests/layoutUrlSync.test.ts"
  - "apps/web/src/components/app/split-layout/tests/splitFocusTracker.test.ts"
  - "apps/web/src/components/entity-detail/EntityDetailNavigationStack.tsx"
  - "apps/web/src/components/navigation-stack/NavigationStack.tsx"
  - "apps/web/src/features/activity/open-entity-in-split.ts"
  - "apps/web/src/features/agents-view/primitives/open-composer.test.ts"
  - "apps/web/src/features/agents-view/primitives/open-composer.ts"
  - "apps/web/src/features/agents-view/primitives/open-page.test.ts"
  - "apps/web/src/features/agents-view/primitives/open-page.ts"
  - "apps/web/src/features/agents-view/views/AgentsView.tsx"
  - "apps/web/src/features/block-md/component/ComposeTask.tsx"
  - "apps/web/src/features/channels-view/channels-view-context.test.tsx"
  - "apps/web/src/features/channels-view/channels-view-context.tsx"
  - "apps/web/src/features/command/CommandMenu.tsx"
  - "apps/web/src/features/command/FavoritesCommands.tsx"
  - "apps/web/src/features/command/Launcher.tsx"
  - "apps/web/src/features/drive-view/drive-host-actions.ts"
  - "apps/web/src/features/favorites/FavoriteContextMenu.tsx"
  - "apps/web/src/features/favorites/sidebar/favorites-section.tsx"
  - "apps/web/src/features/next-soup/utils.test.ts"
  - "apps/web/src/features/next-soup/utils.ts"
  - "apps/web/src/features/notifications/tests/channel-notification-navigation.test.ts"
  - "apps/web/src/features/tasks-view/components/TasksSidebar.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/core/BlockLink.test.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/core/BlockLink.tsx"
  - "apps/web/src/lib/core/contentInstanceRegistry.ts"
  - "apps/web/src/lib/core/orchestrator.tsx"
  - "docs/AGENT_GUIDE/channels.md"
  - "docs/AGENT_GUIDE/navigation.md"
severity: user-facing
source: backfilled
---

# fix(web): move inline detail content ownership to Split Manager

[#6698](https://github.com/macro-inc/macro/pull/6698), merged 2026-09-23.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

A previous slop PR had put the inline detail content ownership in the Block Orchestrator. This corrects that and moves it to a more sensical location. Returns explicit `opened`, `reused`, or `unavailable` results so callers can choose when to show duplicate-content alerts. Makes split history skip correctly skip over duplicate content.

Known follow-up retained from the original PR: changing chat/code routes for the same Agents conversation can reuse the current view without replacing its route. This extraction does not fix that issue.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/components/app/createPreviewSelectionGuard.test.tsx`
- `apps/web/src/components/app/split-layout/tests/layoutHistory.test.ts`
- `apps/web/src/components/app/split-layout/tests/layoutManager.test.ts`
- `apps/web/src/components/app/split-layout/tests/layoutUrlSync.test.ts`
- `apps/web/src/components/app/split-layout/tests/splitFocusTracker.test.ts`
- `apps/web/src/features/agents-view/primitives/open-composer.test.ts`
- `apps/web/src/features/agents-view/primitives/open-page.test.ts`
- `apps/web/src/features/channels-view/channels-view-context.test.tsx`
- `apps/web/src/features/next-soup/utils.test.ts`
- `apps/web/src/features/notifications/tests/channel-notification-navigation.test.ts`
- `apps/web/src/lib/core/component/LexicalMarkdown/component/core/BlockLink.test.tsx`

## Prior art

_not recorded_
