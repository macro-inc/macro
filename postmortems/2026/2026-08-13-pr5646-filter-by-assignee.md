---
pr: 5646
title: "fix(mobile): filter by assignee"
date: 2026-08-13
area: "mobile"
crates:
  - "web"
paths:
  - "apps/web/src/features/next-soup/soup-view/filters-bar/mobile-filter-drawer.tsx"
  - "apps/web/src/features/next-soup/soup-view/filters-bar/use-filter-refinements.tsx"
severity: user-facing
source: enriched
---

# fix(mobile): filter by assignee

[#5646](https://github.com/macro-inc/macro/pull/5646), merged 2026-08-13.

## Symptom

Changing assignees in the mobile filter drawer could leave the task results unfiltered.

## Root cause

The drawer called `setAssigneeFilter` directly instead of the shared refinement handler.

## Fix

Return `handleAssigneeChange` from `useFilterRefinements`. Pass the updated selection through that handler in `mobile-filter-drawer.tsx` so the query and selection use the same update path.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
