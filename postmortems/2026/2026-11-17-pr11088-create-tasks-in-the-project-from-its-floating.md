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
source: backfilled
---

# fix(projects): create tasks in the project from its floating Task pill

[#11088](https://github.com/macro-inc/macro/pull/11088), merged 2026-11-17.

## Symptom

_not recorded_

## Root cause

On phones and tablets a project's Tasks tab showed two create controls: the header's New task, which creates in the project, and the Tasks view's floating `+ Task` pill above the dock. A project page is a child route of the Tasks view, so the app's page action only saw "Tasks" and its pill opened the plain task composer: tasks made from it had no project and never appeared in the list the user was looking at.

## Fix

This follows the CRM record tabs, whose own floating create pill replaces the app's on touch and creates inside the record. The project's Tasks tab now claims the floating slot on touch (priority -0.5, above the app's -1, below screen composers), with a `+ Task` pill that calls the project's create, and the header drops its New task on touch, so there is exactly one control and it creates in the project. Desktop is unchanged. People who can't edit the project get an empty slot instead of the Tasks view's pill, matching desktop, where they have no New task.

Because the device-composition rule only lets a view's entry decide by device what exists, New task becomes a small split view: `features/projects/new-project-task.tsx` (entry, added to the rule's entries), `views/new-project-task.tsx` (header button) and `views/mobile/new-project-task.tsx` (floating pill, which also raises the keyboard in the tap like the Tasks view's pill).

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/projects/browser-test/tasks-header/fixture.tsx`
- `apps/web/src/features/projects/browser-test/tasks-header/tasks-header.browser.e2e.ts`

## Prior art

_not recorded_
