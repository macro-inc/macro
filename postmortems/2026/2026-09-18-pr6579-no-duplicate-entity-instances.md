---
pr: 6579
title: "fix(splits): no duplicate entity instances"
date: 2026-09-18
area: "splits"
crates:
  - "web"
paths:
  - "apps/web/src/components/app/PreviewPanel.tsx"
  - "apps/web/src/components/app/app-sidebar/sidebar.tsx"
  - "apps/web/src/components/app/createPreviewSelectionGuard.test.tsx"
  - "apps/web/src/components/app/createPreviewSelectionGuard.ts"
  - "apps/web/src/components/app/previewTarget.ts"
  - "apps/web/src/components/app/split-layout/history.ts"
  - "apps/web/src/components/app/split-layout/layoutManager.ts"
  - "apps/web/src/components/app/split-layout/mobile/createMobileSwipeLayout.ts"
  - "apps/web/src/components/app/split-layout/tests/layoutManager.test.ts"
  - "apps/web/src/components/app/split-layout/tests/layoutUrlSync.test.ts"
  - "apps/web/src/components/app/split-layout/tests/splitFocusTracker.test.ts"
  - "apps/web/src/components/entity-detail/EntityDetailNavigationStack.test.tsx"
  - "apps/web/src/components/entity-detail/EntityDetailNavigationStack.tsx"
  - "apps/web/src/components/navigation-stack/NavigationStack.tsx"
  - "apps/web/src/features/channels-view/channels-view-context.test.tsx"
  - "apps/web/src/features/channels-view/channels-view-context.tsx"
  - "apps/web/src/features/channels-view/channels-view.tsx"
  - "apps/web/src/features/drive-view/drive-view.tsx"
  - "apps/web/src/features/email-view/components/EmailList.tsx"
  - "apps/web/src/features/email-view/email-view-context.tsx"
  - "apps/web/src/features/email-view/email-view.tsx"
  - "apps/web/src/features/inbox-view/inbox-view.tsx"
  - "apps/web/src/features/tasks-view/components/TasksSidebar.tsx"
  - "apps/web/src/features/tasks-view/components/task-list/TaskList.tsx"
  - "apps/web/src/features/tasks-view/tasks-view-context.tsx"
  - "apps/web/src/features/tasks-view/tasks-view.tsx"
  - "apps/web/src/lib/core/contentInstanceRegistry.ts"
  - "apps/web/src/lib/core/orchestrator.test.tsx"
  - "apps/web/src/lib/core/orchestrator.tsx"
  - "docs/AGENT_GUIDE/channels.md"
  - "docs/AGENT_GUIDE/navigation.md"
severity: user-facing
source: backfilled
---

# fix(splits): no duplicate entity instances

[#6579](https://github.com/macro-inc/macro/pull/6579), merged 2026-09-18.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Moves our duplicate entity check into new Entity Detail world. Also fixes mobile splits by never using Entity Detail on mobile.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/components/app/createPreviewSelectionGuard.test.tsx`
- `apps/web/src/components/app/split-layout/tests/layoutManager.test.ts`
- `apps/web/src/components/app/split-layout/tests/layoutUrlSync.test.ts`
- `apps/web/src/components/app/split-layout/tests/splitFocusTracker.test.ts`
- `apps/web/src/components/entity-detail/EntityDetailNavigationStack.test.tsx`
- `apps/web/src/features/channels-view/channels-view-context.test.tsx`
- `apps/web/src/lib/core/orchestrator.test.tsx`

## Prior art

_not recorded_
