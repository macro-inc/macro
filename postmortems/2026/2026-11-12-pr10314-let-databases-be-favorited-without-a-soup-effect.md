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
source: backfilled
---

# fix(graphql): let databases be favorited without a Soup effect

[#10314](https://github.com/macro-inc/macro/pull/10314), merged 2026-11-12.

## Symptom

_not recorded_

## Root cause

`setFavorite` saved a favorite on a database or form, then failed the whole GraphQL response while hydrating its Soup update, because those kinds have no Soup record. The client treated the committed write as lost and kept retrying it instead of confirming the favorite.

## Fix

- `SoupPatch::hydrate_updated` omits entity kinds Soup does not represent, so these mutations return empty effects.
- Comments in the database and form GraphQL schemas and the favorites client describe the new behavior.
- A test covers mutation effects for entities Soup does not represent.


Macro agent session: https://macro.com/app/agent/beabb984-aba1-5c04-870f-9aef934dfb23

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
