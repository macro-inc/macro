---
pr: 4590
title: "fix(search): include tasks in the local fuzzy search pool"
date: 2026-07-08
area: "search"
crates: []
paths:
  - "js/app/packages/app/component/next-soup/search-context.tsx"
severity: user-facing
source: enriched
---

# fix(search): include tasks in the local fuzzy search pool

[#4590](https://github.com/macro-inc/macro/pull/4590), merged 2026-07-08.

## Symptom

Recent tasks could be missing from search until the service indexed them.

## Root cause

The local fuzzy pool in `js/app/packages/app/component/next-soup/search-context.tsx` omitted tasks from `SEARCH_ENTITY_TYPES`.

## Fix

Add `EntityType.TASK` to the pool. Recent tasks from quick access can now match locally by title.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#1582](https://github.com/macro-inc/macro/pull/1582): also addressed immediate search availability for a newly added entity type.
