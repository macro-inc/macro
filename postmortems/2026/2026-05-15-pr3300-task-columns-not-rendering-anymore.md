---
pr: 3300
title: "fix(soup): task columns not rendering anymore"
date: 2026-05-15
area: "soup"
crates: []
paths:
  - "js/app/packages/app/component/next-soup/soup-view/soup-view.tsx"
severity: user-facing
source: enriched
---

# fix(soup): task columns not rendering anymore

[#3300](https://github.com/macro-inc/macro/pull/3300), merged 2026-05-15.

## Symptom

Task columns stopped rendering in the Soup Tasks view.

## Root cause

`SoupViewList` rendered the generic `ListEntity` even for rows in the tasks view.

## Fix

`soup-view.tsx` selects `TaskListEntity` when the current view is Tasks. It uses `ListEntity` for other views.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
