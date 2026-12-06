---
pr: 1755
title: "fix(search): remove tranform using history query"
date: 2026-03-03
area: "search"
crates: []
paths:
  - "js/app/packages/queries/history/history.ts"
  - "js/app/packages/queries/soup/transform-utils.ts"
severity: user-facing
source: enriched
---

# fix(search): remove tranform using history query

[#1755](https://github.com/macro-inc/macro/pull/1755), merged 2026-03-03.

## Symptom

_not recorded_

## Root cause

The search item mapper in `js/app/packages/queries/soup/transform-utils.ts` subscribed to history to look up missing or default chat names.

## Fix

Remove the history hook from `useSearchResponseItemMapper` and use the result's name directly. Export `historyQueryOptions` from `js/app/packages/queries/history/history.ts`.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
