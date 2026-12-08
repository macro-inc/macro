---
pr: 5106
title: "fix(dynamic-ui): gate optimistic inserts into AI list widgets by query"
date: 2026-07-23
area: "dynamic-ui"
crates:
  - "web"
paths:
  - "apps/web/src/features/dynamic-ui/widgets/List.tsx"
  - "apps/web/src/features/next-soup/filters/query-filters.test.ts"
  - "apps/web/src/features/next-soup/filters/query-filters.ts"
  - "apps/web/src/lib/queries/soup/normalized-cache/operations.test.ts"
severity: user-facing
source: enriched
---

# fix(dynamic-ui): gate optimistic inserts into AI list widgets by query

[#5106](https://github.com/macro-inc/macro/pull/5106), merged 2026-07-23.

## Symptom

A new task or another out-of-scope item could appear in an AI list filtered to emails
after a live or optimistic insert.

## Root cause

The widget's query compiled server filters but did not attach an `itemFilter` to its
normalized cache query.

## Fix

`apps/web/src/features/dynamic-ui/widgets/List.tsx` applies a client matcher derived
from the same query as the server AST.
`apps/web/src/features/next-soup/filters/query-filters.ts` maps the query to the filters
used for cache insertion.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/next-soup/filters/query-filters.test.ts` tests query matching,
and `apps/web/src/lib/queries/soup/normalized-cache/operations.test.ts` covers inserts
into a filtered AI list cache.

## Prior art

- [#5065](https://github.com/macro-inc/macro/pull/5065): Also fixes filter construction for the same AI list widget.
