---
pr: 11088
title: "fix(projects): create tasks in the project from its floating Task pill"
date: 2026-11-17
area: "projects"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/projects/browser-test/tasks-header/fixture.tsx"
  - "apps/web/src/features/projects/browser-test/tasks-header/tasks-header.browser.e2e.ts"
  - "apps/web/src/features/projects/components/project-skeletons.tsx"
  - "apps/web/src/features/projects/new-project-task.tsx"
  - "apps/web/src/features/projects/views/mobile/new-project-task.tsx"
  - "apps/web/src/features/projects/views/new-project-task.tsx"
  - "apps/web/src/features/projects/views/project-tasks-list.tsx"
  - "docs/agent-guide/tasks.md"
  - "rules/ast-grep/tsx-no-device-composition.yml"
severity: user-facing
source: enriched
---

# fix(projects): create tasks in the project from its floating Task pill

[#11088](https://github.com/macro-inc/macro/pull/11088), merged 2026-11-17.

## Symptom

On touch devices, a project's Tasks tab showed two creation controls. The floating Task pill created an unassigned task that did not appear in the project.

## Root cause

The project route inherited the generic Tasks floating action while rendering its own project-specific header button.

## Fix

Mount the project-aware create entry from `project-tasks-list.tsx`. Use the project floating action on touch and the header button on desktop, and hide creation for read-only viewers.

## How it was found

_not recorded_

## Prevention

Extend `features/projects/browser-test/tasks-header/tasks-header.browser.e2e.ts` to check the touch action and read-only behavior.

## Prior art

None found.
