---
pr: 8953
title: "fix(projects): let the sidebar projects list fill the panel"
date: 2026-10-28
area: "projects"
crates:
  - "web"
paths:
  - "apps/web/src/features/projects/views/projects-sidebar.tsx"
  - "apps/web/src/features/tasks-view/components/TasksSidebar.tsx"
severity: user-facing
source: enriched
---

# fix(projects): let the sidebar projects list fill the panel

[#8953](https://github.com/macro-inc/macro/pull/8953), merged 2026-10-28.

## Symptom

My projects in the Tasks sidebar scrolled inside a short fixed-height box while space remained below it.

## Root cause

In `projects-sidebar.tsx`, the list was capped at 13 rem, and the connector import card occupied normal layout space in `TasksSidebar.tsx`.

## Fix

Let the expanded project section fill the available height and scroll its inner list. Position the import card at the bottom as an overlay.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
