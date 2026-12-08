---
pr: 6619
title: "fix: reactive favorites in gql"
date: 2026-09-18
area: "repo"
crates:
  - "web"
paths:
  - "apps/web/src/lib/queries/favorites/graphql.test.tsx"
  - "apps/web/src/lib/service-clients/service-storage/graphql-favorites.ts"
severity: user-facing
source: enriched
---

# fix: reactive favorites in gql

[#6619](https://github.com/macro-inc/macro/pull/6619), merged 2026-09-18.

## Symptom

Mounted favorite rows could keep preview or avatar subscriptions for the wrong entity after the list changed.

## Root cause

`mapGraphqlFavorite` stripped the ID used to reconcile GraphQL list rows.

## Fix

`graphql-favorites.ts` retains the GraphQL ID in the mapped favorite. The renderer can use that identity across updates.

## How it was found

_not recorded_

## Prevention

`apps/web/src/lib/queries/favorites/graphql.test.tsx` checks mounted row identity across additions, removals, and reordering.

## Prior art

None found.
