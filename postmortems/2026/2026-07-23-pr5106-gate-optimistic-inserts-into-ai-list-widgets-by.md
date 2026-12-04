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
source: backfilled
---

# fix(dynamic-ui): gate optimistic inserts into AI list widgets by query

[#5106](https://github.com/macro-inc/macro/pull/5106), merged 2026-07-23.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

The dynamic-UI List widget drove its soup query with no client `itemFilter`, so the normalized cache prepended any optimistically/WS-inserted entity into it (e.g. a new task showing up in an email-scoped list). It now attaches an `itemFilter` derived from the same `Query` that produced the AST, reusing `filterSoupItemByRequestBody` and `defineQueryFilters`' nil-fills to reject out-of-scope items while still admitting matching ones optimistically.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/next-soup/filters/query-filters.test.ts`
- `apps/web/src/lib/queries/soup/normalized-cache/operations.test.ts`

## Prior art

_not recorded_
