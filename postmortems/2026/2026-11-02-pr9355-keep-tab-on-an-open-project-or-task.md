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
source: enriched
---

# fix(tasks): keep Tab on an open project or task

[#9355](https://github.com/macro-inc/macro/pull/9355), merged 2026-11-02.

## Symptom

Tab or Shift+Tab could switch Tasks sidebar tabs and close an open project or task.

## Root cause

`TasksSidebar` handled those keys unconditionally. A breakpoint remount could overwrite an open document's hotkey override.

## Fix

Check for an open project or selected task at keypress time in `TasksSidebar.tsx`. Let native focus navigation proceed on detail views and retain tab cycling over lists.

## How it was found

_not recorded_

## Prevention

`TasksSidebar.test.tsx` exercises tab handling for list and open-detail contexts.

## Prior art

None found.
