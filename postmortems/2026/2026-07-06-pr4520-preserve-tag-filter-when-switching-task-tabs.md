---
pr: 4520
title: "fix(tags): preserve tag filter when switching task tabs"
date: 2026-07-06
area: "tags"
crates: []
paths:
  - "js/app/packages/app/component/next-soup/soup-view/soup-view-tabs.tsx"
severity: user-facing
source: backfilled
---

# fix(tags): preserve tag filter when switching task tabs

[#4520](https://github.com/macro-inc/macro/pull/4520), merged 2026-07-06.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Tag filters were lost when switching between the task tabs while every other filter carried over. The tab-switch preservation in `applyTabPreset` rebuilds the query from `soup.predicates` refinements, but tags are a query-only refinement with no backing predicate, so they were dropped. Carry the active `tagFilters` forward explicitly.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
