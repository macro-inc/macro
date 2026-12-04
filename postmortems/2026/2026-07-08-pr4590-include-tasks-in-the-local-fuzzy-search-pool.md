---
pr: 4590
title: "fix(search): include tasks in the local fuzzy search pool"
date: 2026-07-08
area: "search"
crates: []
paths:
  - "js/app/packages/app/component/next-soup/search-context.tsx"
severity: user-facing
source: backfilled
---

# fix(search): include tasks in the local fuzzy search pool

[#4590](https://github.com/macro-inc/macro/pull/4590), merged 2026-07-08.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Adds TASK to the search view's local fuzzy pool so recent/just-created tasks match by title from quick access even before the service indexes them. This is the local-fuzzy half only — full task search coverage still depends on the service index plus the separate create-menu indexing fix (019f1f63).

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
