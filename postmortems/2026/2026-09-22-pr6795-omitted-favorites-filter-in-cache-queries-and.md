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
source: backfilled
---

# Fix omitted Favorites filter in cache queries and optimistic updates

[#6795](https://github.com/macro-inc/macro/pull/6795), merged 2026-09-22.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Fix an issue where we were missing a filter argument

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/queries/favorites/graphql.test.tsx`
- `apps/web/src/lib/service-clients/service-storage/graphql-favorites.test.ts`

## Prior art

_not recorded_
