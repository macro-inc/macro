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
source: backfilled
---

# fix(projects): preserve sidebar when switching projects

[#7455](https://github.com/macro-inc/macro/pull/7455), merged 2026-10-04.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Clicking a project in the Tasks sidebar replaced the split entry and remounted the whole Tasks shell. Navigate within the existing Tasks route so the sidebar stays mounted while project content loads.

## How it was found

_not recorded_

## Prevention

- Reproduced sidebar remounts in the browser and verified stable Projects/Tags control identities across repeated project navigation after the fix.
- Passed 12 focused sidebar and route tests; removed the newly added test at the user's request.
- Passed TypeScript checking and `just check`.

## Prior art

_not recorded_
