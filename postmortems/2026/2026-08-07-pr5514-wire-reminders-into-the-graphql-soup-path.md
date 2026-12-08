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
source: enriched
---

# fix(soup): wire reminders into the GraphQL soup path

[#5514](https://github.com/macro-inc/macro/pull/5514), merged 2026-08-07.

## Symptom

With the GraphQL list enabled, the Reminders views were empty and Signal omitted reminders.

## Root cause

`makeGraphqlFilters` discarded the reminder filter, the item fragment omitted reminder fields, and `mapGraphqlSoupItem` discarded reminder rows.

## Fix

`graphql/ast.ts` compiles reminder filters and `soup.graphql` requests schedule and reference fields. `graphql-soup.ts` maps the reminder rows, and `graphql_soup/src/objects.rs` exposes referenced file type and subtype for icons.

## How it was found

_not recorded_

## Prevention

`apps/web/src/lib/queries/soup/graphql/ast.test.ts` adds reminder opt-in and filter mapping coverage.

## Prior art

None found.
