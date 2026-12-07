---
pr: 11228
title: "fix(projects): clean up All projects rows and project tabs on touch"
date: 2026-11-18
area: "projects"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/components/app/mobile/MobilePageActionRow.test.tsx"
  - "apps/web/src/components/app/mobile/MobilePageCreateButton.test.tsx"
  - "apps/web/src/components/app/mobile/MobilePageCreateButton.tsx"
  - "apps/web/src/components/app/mobile/use-mobile-nav.ts"
  - "apps/web/src/components/view-shell/MobileFilterDrawer.tsx"
  - "apps/web/src/features/projects/add-project-tasks.tsx"
  - "apps/web/src/features/projects/browser-test/tasks-header/fixture.tsx"
  - "apps/web/src/features/projects/browser-test/tasks-header/stubs.tsx"
  - "apps/web/src/features/projects/browser-test/tasks-header/tasks-header.browser.e2e.ts"
  - "apps/web/src/features/projects/components/project-row.tsx"
  - "apps/web/src/features/projects/components/project-skeletons.tsx"
  - "apps/web/src/features/projects/new-project-task.tsx"
  - "apps/web/src/features/projects/primitives/add-project-tasks.ts"
  - "apps/web/src/features/projects/project-detail.tsx"
  - "apps/web/src/features/projects/project-unavailable.tsx"
  - "apps/web/src/features/projects/views/add-project-tasks.test.tsx"
  - "apps/web/src/features/projects/views/add-project-tasks.tsx"
  - "apps/web/src/features/projects/views/mobile/add-project-tasks.tsx"
  - "apps/web/src/features/projects/views/project-tasks-list.tsx"
  - "apps/web/src/features/projects/views/project-workspace.test.tsx"
  - "apps/web/src/features/projects/views/project-workspace.tsx"
  - "apps/web/src/features/projects/views/projects-collection.tsx"
  - "apps/web/src/features/tasks-view/components/TasksControls.tsx"
  - "apps/web/src/features/tasks-view/components/TasksFilterDrawer.tsx"
  - "apps/web/src/lib/i18n/locales/en/mobile.ts"
  - "docs/agent-guide/tasks.md"
  - "rules/ast-grep/tsx-no-device-composition.yml"
severity: user-facing
source: enriched
---

# fix(projects): clean up All projects rows and project tabs on touch

[#11228](https://github.com/macro-inc/macro/pull/11228), merged 2026-11-18.

## Symptom

On touch, All projects cramped names and left an empty Updated column. The project Overview tab could show a generic task action that created outside the project.

## Root cause

The touch list inherited the desktop grid, and the project-specific floating action mounted only inside the Tasks list.

## Fix

Projects render touch rows with names and key property icons. `MobilePageCreateButton.tsx` and `use-mobile-nav.ts` use the foreground project so the contextual task action applies across project tabs.

## How it was found

_not recorded_

## Prevention

The project workspace, mobile create-action tests, and `projects/browser-test/tasks-header/tasks-header.browser.e2e.ts` cover the contextual task action and header.

## Prior art

- [#11088](https://github.com/macro-inc/macro/pull/11088): Added the project-specific floating task creation action.
