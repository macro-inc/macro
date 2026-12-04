---
pr: 7455
title: "fix(projects): preserve sidebar when switching projects"
date: 2026-10-04
area: "projects"
crates:
  - "web"
paths:
  - "apps/web/src/features/tasks-view/components/TasksSidebar.tsx"
  - "docs/AGENT_GUIDE/tasks.md"
severity: user-facing
source: enriched
---

# fix(projects): preserve sidebar when switching projects

[#7455](https://github.com/macro-inc/macro/pull/7455), merged 2026-10-04.

## Symptom

Clicking a project in the Tasks sidebar remounted the sidebar while the project loaded.

## Root cause

`TasksSidebar.tsx` called `openProject` on a regular click, replacing the split entry and its Tasks shell.

## Fix

A regular click now navigates to the project overview within the existing Tasks route. Shift-click continues to open the project in a separate split.

## How it was found

A browser reproduction showed the sidebar remounting on project switches.

## Prevention

No new regression test added.

## Prior art

None found.
