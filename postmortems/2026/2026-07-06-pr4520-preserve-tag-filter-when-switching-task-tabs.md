---
pr: 4520
title: "fix(tags): preserve tag filter when switching task tabs"
date: 2026-07-06
area: "tags"
crates: []
paths:
  - "js/app/packages/app/component/next-soup/soup-view/soup-view-tabs.tsx"
severity: user-facing
source: enriched
---

# fix(tags): preserve tag filter when switching task tabs

[#4520](https://github.com/macro-inc/macro/pull/4520), merged 2026-07-06.

## Symptom

Switching task tabs cleared previously selected tag filters.

## Root cause

`applyTabPreset` rebuilt the query from `soup.predicates`. Tag filters exist only in the query and had no predicate to carry over.

## Fix

`soup-view-tabs.tsx` captures the active `tagFilters` explicitly. The rebuilt query retains that selection when switching tabs.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
