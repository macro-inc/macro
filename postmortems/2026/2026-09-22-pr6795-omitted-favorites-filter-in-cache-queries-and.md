---
pr: 6795
title: "Fix omitted Favorites filter in cache queries and optimistic updates"
date: 2026-09-22
area: "unknown"
crates:
  - "web"
paths:
  - "apps/web/src/lib/queries/favorites/graphql.test.tsx"
  - "apps/web/src/lib/queries/favorites/graphql.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql-favorites.test.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql-favorites.ts"
severity: user-facing
source: enriched
---

# Fix omitted Favorites filter in cache queries and optimistic updates

[#6795](https://github.com/macro-inc/macro/pull/6795), merged 2026-09-22.

## Symptom

_not recorded_

## Root cause

The unfiltered favorites cache paths omitted the `filter` GraphQL variable.

## Fix

Reuse `UNFILTERED_FAVORITES_VARIABLES` with explicit `filter: null` in the favorites query and cache targets. Use the same variables for the cache projection.

## How it was found

_not recorded_

## Prevention

Update `graphql.test.tsx` and `graphql-favorites.test.ts` to cover explicit null variables.

## Prior art

- [#6619](https://github.com/macro-inc/macro/pull/6619): introduced reactive GraphQL handling for favorites.
