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
source: backfilled
---

# fix(mobile): refine task views and navigation defaults

[#7778](https://github.com/macro-inc/macro/pull/7778), merged 2026-10-08.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

- Move Reviews from mobile Tasks tabs to the feature-gated More drawer.
- Remove the separate mobile task toolbar and retain the compact controls drawer.
- Fall back from Board to List on mobile, preserving task state and replacing the layout URL parameter.
- Open mobile Files on Recent and Reviews on Pull requests / All, including when reusing an existing pane.
- Preserve desktop defaults and explicit tab links.

## How it was found

_not recorded_

## Prevention

- 127 focused tests passed.
- `bun run type-check` passed.
- `just check` and `git diff --check` passed.
- Browser verification skipped by request.

## Prior art

_not recorded_
