---
pr: 12489
title: "fix(tasks): navigate out of saved views on tab selection"
date: 2026-11-30
area: "tasks"
crates:
  - "web"
paths:
  - "apps/web/src/features/tasks-view/AGENTS.md"
  - "apps/web/src/features/tasks-view/route.test.tsx"
  - "apps/web/src/features/tasks-view/tasks-view-context.tsx"
  - "docs/agent-guide/tasks.md"
severity: user-facing
source: backfilled
---

# fix(tasks): navigate out of saved views on tab selection

[#12489](https://github.com/macro-inc/macro/pull/12489), merged 2026-11-30.

## Symptom

_not recorded_

## Root cause

Selecting a built-in Tasks tab from a saved view retained the saved-view ID in the destination URL. The tab's filters then changed the selected saved draft instead of leaving the saved view.

## Fix

- Navigate with the requested built-in tab and an explicitly cleared saved-view ID before applying tab filters.
- Preserve the saved definition and restore its stored filters on Back without marking a clean saved draft dirty during the switch.
- Extend existing route tests across all six task/project tab destinations, clean and edited saved views, open task detail, and history restoration.
- Document built-in tab navigation and correct the saved-view draft leave-prompt instructions.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/tasks-view/route.test.tsx`

## Prior art

_not recorded_
