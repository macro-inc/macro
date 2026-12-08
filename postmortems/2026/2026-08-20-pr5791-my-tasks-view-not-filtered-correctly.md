---
pr: 5791
title: "fix(soup): my tasks view not filtered correctly"
date: 2026-08-20
area: "soup"
crates:
  - "web"
paths:
  - "apps/web/src/features/next-soup/soup-view/filters-bar/use-filter-refinements.tsx"
severity: user-facing
source: enriched
---

# fix(soup): my tasks view not filtered correctly

[#5791](https://github.com/macro-inc/macro/pull/5791), merged 2026-08-20.

## Symptom

My Tasks did not apply the expected assignee filtering.

## Root cause

The filter refinements derived a separate implicit current-user selection for the My Tasks picker.

## Fix

Remove the picker-specific default and read the active assignees directly from `assigneeFilter` in `apps/web/src/features/next-soup/soup-view/filters-bar/use-filter-refinements.tsx`. The picker and its chips now share the same selection source.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#5646](https://github.com/macro-inc/macro/pull/5646): previously changed assignee filtering on mobile.
