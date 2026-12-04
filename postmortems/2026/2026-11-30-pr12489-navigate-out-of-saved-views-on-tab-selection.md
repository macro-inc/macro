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
source: enriched
---

# fix(tasks): navigate out of saved views on tab selection

[#12489](https://github.com/macro-inc/macro/pull/12489), merged 2026-11-30.

## Symptom

Selecting a built-in Tasks tab from a saved view could leave the saved view selected and
change its draft filters.

## Root cause

The destination search retained the saved-view ID and tab filters changed while the
saved draft was still active.

## Fix

`apps/web/src/features/tasks-view/tasks-view-context.tsx` clears the saved-view ID in
the destination and navigates before applying the built-in filters. History can restore
the saved view with its original definition.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/tasks-view/route.test.tsx` covers all six tab destinations,
edited and clean drafts, open task detail, and history restoration.

## Prior art

None found.
