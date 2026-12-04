---
pr: 7568
title: "fix(drive): show active filter counts and preserve menu selections"
date: 2026-10-20
area: "drive"
crates:
  - "web"
paths:
  - "apps/web/src/components/view-shell/ListDropdowns.test.tsx"
  - "apps/web/src/components/view-shell/ListDropdowns.tsx"
  - "apps/web/src/components/view-shell/index.ts"
  - "apps/web/src/features/drive-view/views/drive-filter-menu.tsx"
  - "apps/web/src/features/email-view/components/EmailControls.tsx"
  - "apps/web/src/features/next-soup/soup-view/filters-bar/filter-menu.tsx"
  - "apps/web/src/features/projects/views/projects-collection.test.tsx"
  - "apps/web/src/features/projects/views/projects-collection.tsx"
  - "apps/web/src/features/reviews-view/components/ReviewsControls.tsx"
  - "apps/web/src/features/tasks-view/components/TasksControls.tsx"
  - "docs/agent-guide/files.md"
severity: user-facing
source: backfilled
---

# fix(drive): show active filter counts and preserve menu selections

[#7568](https://github.com/macro-inc/macro/pull/7568), merged 2026-10-20.

## Symptom

_not recorded_

## Root cause

Drive's desktop filter trigger did not show that filters were applied, unlike Email, Tasks, Reviews, and Projects. Rebuilding equivalent filter groups or options during a press could also dispose the active row and interrupt selection.

## Fix

- Share `ListFilterCountBadge` across the five views and show Drive's existing active-filter count on its desktop trigger.
- Key filter groups and checkbox/radio options by ID so refreshed arrays preserve the correct row and submenu state, including when another group is inserted.
- Preserve current selection behavior: Shift keeps multi-select menus open; an ordinary selection closes them.
- Merge current main, retain the Email reading-pane control, update the regression interaction for Shift selection, and document Drive's badge behavior in the app guide.

Original visual evidence: [Drive before](https://cursor.com/agents/bc-61235311-b6e4-414e-958e-e9303f16f79c/artifacts?path=%2Fopt%2Fcursor%2Fartifacts%2Fdrive-filter-before.png), [Drive with two filters](https://cursor.com/agents/bc-61235311-b6e4-414e-958e-e9303f16f79c/artifacts?path=%2Fopt%2Fcursor%2Fartifacts%2Fdrive-filter-after.png), [Email comparison](https://cursor.com/agents/bc-61235311-b6e4-414e-958e-e9303f16f79c/artifacts?path=%2Fopt%2Fcursor%2Fartifacts%2Femail-filter-after.png).

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/components/view-shell/ListDropdowns.test.tsx`
- `apps/web/src/features/projects/views/projects-collection.test.tsx`

## Prior art

_not recorded_
