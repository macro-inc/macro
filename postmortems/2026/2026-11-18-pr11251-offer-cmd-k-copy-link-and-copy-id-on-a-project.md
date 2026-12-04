---
pr: 11251
title: "fix(projects): offer Cmd+K Copy link and Copy ID on a project page"
date: 2026-11-18
area: "projects"
crates:
  - "web"
paths:
  - "apps/web/src/features/projects/project-detail.tsx"
  - "docs/agent-guide/tasks.md"
severity: user-facing
source: enriched
---

# fix(projects): offer Cmd+K Copy link and Copy ID on a project page

[#11251](https://github.com/macro-inc/macro/pull/11251), merged 2026-11-18.

## Symptom

Cmd+K on a project page did not offer Copy link or Copy ID.

## Root cause

`project-detail.tsx` did not register the shared entity commands for the open project.

## Fix

The project Overview registers commands with `useBlockEntityCommands` in its panel scope. The Tasks section keeps its row commands, and a Home preview uses its own scope.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
