---
pr: 9355
title: "fix(tasks): keep Tab on an open project or task"
date: 2026-11-02
area: "tasks"
crates:
  - "web"
paths:
  - "apps/web/src/features/tasks-view/AGENTS.md"
  - "apps/web/src/features/tasks-view/components/TasksSidebar.test.tsx"
  - "apps/web/src/features/tasks-view/components/TasksSidebar.tsx"
severity: user-facing
source: backfilled
---

# fix(tasks): keep Tab on an open project or task

[#9355](https://github.com/macro-inc/macro/pull/9355), merged 2026-11-02.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Pressing Tab or Shift+Tab on a project page under Tasks left the project, because `TasksSidebar` binds those keys to cycle its tabs and nothing on project detail stopped it; a task had the same problem once the view crossed its layout breakpoint, which remounts the sidebar after Notebook's override and eclipses it. `TasksSidebar` now declines both keys at press time while a project or task is open, so they follow native focus order in every layout and still cycle tabs over a list. An override on project detail was tried first and dropped, because one narrow-and-widen defeated it the same way.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/tasks-view/components/TasksSidebar.test.tsx`

## Prior art

_not recorded_
