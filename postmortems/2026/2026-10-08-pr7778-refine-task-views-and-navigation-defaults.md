---
pr: 7778
title: "fix(mobile): refine task views and navigation defaults"
date: 2026-10-08
area: "mobile"
crates:
  - "web"
paths:
  - "apps/web/src/components/app/mobile/MobileDockRow.test.tsx"
  - "apps/web/src/components/app/mobile/MobileDockRow.tsx"
  - "apps/web/src/components/app/mobile/mobile-nav-views.ts"
  - "apps/web/src/components/app/mobile/use-mobile-nav.ts"
  - "apps/web/src/components/app/split-layout/tests/stacked-panes.test.ts"
  - "apps/web/src/features/tasks-view/components/TasksControls.tsx"
  - "apps/web/src/features/tasks-view/components/TasksHeader.tsx"
  - "apps/web/src/features/tasks-view/components/TasksMobileTabs.tsx"
  - "apps/web/src/features/tasks-view/primitives/create-tasks-view-search.test.ts"
  - "apps/web/src/features/tasks-view/primitives/create-tasks-view-search.ts"
  - "apps/web/src/features/tasks-view/tasks-view-context.tsx"
  - "docs/AGENT_GUIDE/surfaces.md"
  - "docs/AGENT_GUIDE/tasks.md"
severity: user-facing
source: enriched
---

# fix(mobile): refine task views and navigation defaults

[#7778](https://github.com/macro-inc/macro/pull/7778), merged 2026-10-08.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Move Reviews from `TasksMobileTabs.tsx` to the flagged More drawer in `MobileDockRow.tsx` and use the compact task controls drawer. Update mobile task routing to replace Board with List and set the Files and Reviews landing tabs, including when reusing a pane.

## How it was found

_not recorded_

## Prevention

Update `apps/web/src/components/app/mobile/MobileDockRow.test.tsx`, the split layout's `stacked-panes.test.ts`, and `features/tasks-view/primitives/create-tasks-view-search.test.ts` for navigation and layout defaults.

## Prior art

None found.
