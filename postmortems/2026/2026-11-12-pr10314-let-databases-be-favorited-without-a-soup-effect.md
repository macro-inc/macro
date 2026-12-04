---
pr: 10314
title: "fix(graphql): let databases be favorited without a Soup effect"
date: 2026-11-12
area: "graphql"
crates:
  - "complete_graph"
  - "graphql_soup"
  - "web"
paths:
  - "apps/web/src/lib/service-clients/service-storage/graphql-favorites.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql/database-entity.graphql"
  - "apps/web/src/lib/service-clients/service-storage/graphql/form-entity.graphql"
  - "crates/complete_graph/src/schema/test/soup_patches.rs"
  - "crates/graphql_soup/AGENTS.md"
  - "crates/graphql_soup/src/objects.rs"
severity: user-facing
source: enriched
---

# fix(graphql): let databases be favorited without a Soup effect

[#10314](https://github.com/macro-inc/macro/pull/10314), merged 2026-11-12.

## Symptom

Favoriting a database or form could save successfully but return a GraphQL error that led to retries.

## Root cause

The mutation hydrated a Soup update for an entity kind that had no corresponding Soup record.

## Fix

Skip unsupported entity kinds in `SoupPatch::hydrate_updated`. The favorite write can then return successfully with empty Soup effects.

## How it was found

_not recorded_

## Prevention

Cover those mutation effects in `crates/complete_graph/src/schema/test/soup_patches.rs`.

## Prior art

None found.
