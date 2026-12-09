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
source: enriched
---

# fix(drive): show active filter counts and preserve menu selections

[#7568](https://github.com/macro-inc/macro/pull/7568), merged 2026-10-20.

## Symptom

Drive's desktop filter button did not show an active filter count. Some filter selections could be interrupted by a menu refresh during a press.

## Root cause

Drive did not render a count badge, and the menu keyed groups and options by object identity rather than stable IDs.

## Fix

Add shared `ListFilterCountBadge` in `ListDropdowns.tsx` and display Drive's active count. Key group and option rendering by ID and preserve ordinary and Shift selection behavior.

## How it was found

_not recorded_

## Prevention

Update the interaction regression in `ListDropdowns.test.tsx` and filter behavior coverage in `projects-collection.test.tsx`.

## Prior art

None found.
