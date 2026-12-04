---
pr: 9114
title: "fix(home): show projects with live notifications in the feed"
date: 2026-10-30
area: "home"
crates:
  - "agent_code_mode"
  - "graphql_soup_filter_input"
  - "graphql_work_feed"
  - "item_filters"
  - "sdk"
  - "sdk-docs"
  - "soup"
  - "web"
  - "work_feed"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/components/app/split-layout/layoutManager.ts"
  - "apps/web/src/components/app/split-layout/tests/claimed-replace.test.ts"
  - "apps/web/src/features/home/components/HomeFilters.tsx"
  - "apps/web/src/features/home/components/HomeList.tsx"
  - "apps/web/src/features/home/home-facets.ts"
  - "apps/web/src/features/home/persistence.test.ts"
  - "apps/web/src/features/home/persistence.ts"
  - "apps/web/src/features/home/queries/home-query.ts"
  - "apps/web/src/features/home/queries/home-results.test.ts"
  - "apps/web/src/features/home/queries/home-search.ts"
  - "apps/web/src/features/home/types.ts"
  - "apps/web/src/features/home/work-feed/core/work-feed.ts"
  - "apps/web/src/features/home/work-feed/home-scope.test.ts"
  - "apps/web/src/features/home/work-feed/home-scope.ts"
  - "apps/web/src/features/home/work-feed/queries/decode.ts"
  - "apps/web/src/features/next-soup/filters/filter-store/compile.ts"
  - "apps/web/src/features/next-soup/filters/filter-store/types.ts"
  - "apps/web/src/features/next-soup/filters/query-filters.ts"
  - "apps/web/src/features/next-soup/sidebar/soup-filter-presets.ts"
  - "apps/web/src/features/next-soup/utils.test.ts"
  - "apps/web/src/features/next-soup/utils.ts"
  - "apps/web/src/features/soup/filters/facets/constants.ts"
  - "apps/web/src/lib/queries/soup/graphql/ast.ts"
  - "apps/web/src/lib/service-clients/service-search/generated/models/initiativeFilters.ts"
  - "apps/web/src/lib/service-clients/service-search/openapi.json"
  - "apps/web/src/lib/service-clients/service-storage/generated/schemas/apiEntityFilterAst.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/schemas/initiativeFilters.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/zod.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql/generated/graphql.ts"
  - "apps/web/src/lib/service-clients/service-storage/openapi.json"
  - "crates/agent_code_mode/src/domain/documentation.json"
  - "crates/graphql_soup_filter_input/src/lib.rs"
  - "crates/graphql_soup_filter_input/src/test.rs"
  - "crates/graphql_work_feed/src/inputs.rs"
  - "crates/item_filters/AGENTS.md"
  - "crates/item_filters/src/ast/initiative.rs"
  - "crates/item_filters/src/ast/tests.rs"
  - "crates/item_filters/src/lib.rs"
  - "crates/soup/src/inbound/axum_router.rs"
  - "crates/soup/src/inbound/axum_router/tests.rs"
  - "crates/soup/src/outbound/pg_soup_repo/expanded/dynamic/initiative.rs"
  - "crates/soup/src/outbound/pg_soup_repo/notified/test.rs"
  - "crates/work_feed/src/domain/models.rs"
  - "crates/work_feed/src/domain/policy.rs"
  - "crates/work_feed/src/domain/policy/test.rs"
  - "docs/agent-guide/documents.md"
  - "docs/agent-guide/home.md"
  - "packages/sdk-docs/reference/generated/search/types.gen/type-aliases/InitiativeFilters.md"
  - "packages/sdk-docs/reference/generated/storage/types.gen/type-aliases/ApiEntityFilterAst.md"
  - "packages/sdk-docs/reference/generated/storage/types.gen/type-aliases/InitiativeFilters.md"
  - "packages/sdk/generated/search/types.gen.ts"
  - "packages/sdk/generated/storage/types.gen.ts"
  - "packages/sdk/specs/search.json"
  - "packages/sdk/specs/storage.json"
  - "static_assets/schema.graphql"
severity: user-facing
source: enriched
---

# fix(home): show projects with live notifications in the feed

[#9114](https://github.com/macro-inc/macro/pull/9114), merged 2026-10-30.

## Symptom

Home omitted task projects with active access or discussion notifications.

## Root cause

Soup treated initiatives as opt-in, and the Home queries and work feed did not include them based on notification state.

## Fix

Home opts in to notified initiatives and distinguishes task projects from folders in its type filters. The backend carries notification state through the initiative filter, and the work feed includes initiative rows.

## How it was found

_not recorded_

## Prevention

`home/work-feed/home-scope.test.ts` and `soup/src/outbound/pg_soup_repo/notified/test.rs` update notified project coverage.

## Prior art

None found.
