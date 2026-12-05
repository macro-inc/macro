---
pr: 3757
title: "fix: fix task dedup soup query"
date: 2026-06-04
area: "repo"
crates: []
paths:
  - "js/app/packages/block-md/component/TaskDuplicateList.tsx"
severity: user-facing
source: enriched
---

# fix: fix task dedup soup query

[#3757](https://github.com/macro-inc/macro/pull/3757), merged 2026-06-04.

## Symptom

_not recorded_

## Root cause

The similar-task query in `TaskDuplicateList.tsx` omitted the common unified-list filters.

## Fix

Spread `QUERY_FILTERS_BASE` into the query built by `SimilarTasksInner`. The dedup view now requests its results with the shared filter defaults.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#3745](https://github.com/macro-inc/macro/pull/3745): Previously fixed the task dedup frontend in the same component.
