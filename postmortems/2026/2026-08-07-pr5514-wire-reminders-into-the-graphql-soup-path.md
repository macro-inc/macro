---
pr: 5514
title: "fix(soup): wire reminders into the GraphQL soup path"
date: 2026-08-07
area: "soup"
crates:
  - "graphql_soup"
  - "web"
paths:
  - "apps/web/src/lib/queries/soup/graphql/ast.test.ts"
  - "apps/web/src/lib/queries/soup/graphql/ast.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql-soup.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql/generated/graphql.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql/soup.graphql"
  - "crates/graphql_soup/src/objects.rs"
  - "static_assets/schema.graphql"
severity: user-facing
source: backfilled
---

# fix(soup): wire reminders into the GraphQL soup path

[#5514](https://github.com/macro-inc/macro/pull/5514), merged 2026-08-07.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

_not recorded_

## How it was found

_not recorded_

## Prevention

- `cargo test -p complete_graph sdl` — 5 passed, including the committed-SDL contract test
- `cargo test -p graphql_soup` — 13 passed
- 4 new cases in `ast.test.ts` covering the opt-in, `completed`/`fired`, id/entity literals and the unknown-literal throw — 21 passed
- `soup-filter-presets`, `query-filters`, `next-soup/utils`, `reminders`, `compile`, `make-mark-done-action` all pass
- `cargo fmt --check`, clippy and biome clean

`static_assets/schema.graphql` and `graphql/generated/graphql.ts` are regenerated, not hand-edited.

## Prior art

_not recorded_
