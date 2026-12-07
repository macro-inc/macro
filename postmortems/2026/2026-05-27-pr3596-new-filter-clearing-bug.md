---
pr: 3596
title: "fix(soup): new filter clearing bug"
date: 2026-05-27
area: "soup"
crates: []
paths:
  - "js/app/packages/app/component/next-soup/soup-view/filters-bar/use-filter-refinements.tsx"
severity: user-facing
source: enriched
---

# fix(soup): new filter clearing bug

[#3596](https://github.com/macro-inc/macro/pull/3596), merged 2026-05-27.

## Symptom

Clearing an Inbox type filter could leave the query out of sync with the filter selections.

## Root cause

`useFilterRefinements` added or removed query parts per option, while the Inbox type filter needed a combined query for all active types.

## Fix

Build the Inbox type query from the full active selection and replace the old query on changes. Use the same builder with an empty selection when clearing in `use-filter-refinements.tsx`.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#2900](https://github.com/macro-inc/macro/pull/2900): Previously addressed stale sub-filter caches when resetting a view.
