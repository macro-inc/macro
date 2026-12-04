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
source: backfilled
---

# fix(home): show projects with live notifications in the feed

[#9114](https://github.com/macro-inc/macro/pull/9114), merged 2026-10-30.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Home never showed a project (initiative) that had a live notification. Soup treats projects as opt-in, and neither Home's feed query nor the older inbox presets ever opted in, so a project's access request or discussion notification was created and delivered but had no Home row to carry it; the only place it surfaced was the project's share modal, and refreshing Home changed nothing.

Desktop Home Signal reads the server work feed whenever GraphQL Soup is on, which is everyone, so the feed itself gains a task project item kind: keyed on the initiative entity, opted in by the Signal membership filter the way agent sessions are, exposed through the GraphQL enum and the regenerated schema and web types, and selected by Home's Projects type filter. The Soup query path below stays for touch devices, Noise and search.

Backend: a notification-state literal on the initiative filter (`ns` in the AST, `notificationState` in the GraphQL input, `notification_filters` on the REST DTO), folded into the initiative gate the same way folders fold theirs. The REST AST request type gains the `if` key it was missing, so both transports carry the filter. Any initiative literal opts the query in, so a not-done filter alone surfaces projects, mirroring agent sessions.

Web: the facet filter DSL gets an opt-in `if` target, deliberately not an entity target: `confine` must not nil-fill it, because any initiative literal, a nil id included, would opt every confined query into the initiative partition and drop its local-cache eligibility. Home's feed opts projects in on not-done notifications and drops that clause when the Type filter leaves projects out. The Type filter's folder option was still labeled Projects with a folder icon, a leftover from when folders were called projects, while Search calls it Folders; it is now Folders, and a separate Projects option with the project icon selects task projects in the work feed and in search. Its id is `initiatives`, so a saved `projects` selection, which always meant folders, migrates to Folders. The project row renders like a document with a pending request: the plain item row with an unread dot, and opening it lands on the project with Share showing the request. Projects have no Home preview, so activating the row opens the project in place rather than selecting a row that shows nothing. List rows now open projects through the Tasks-hosted project content that every other surface uses, whose identity is the project itself, so a project already open in another split is focused instead of getting a blank legacy `initiative-view` pane beside it. That focus also needed a split-layout fix: opening hosted content in place activated the source split right after the router had yielded the replace to the pane already claiming the content, taking focus straight back, so the source split is now activated before the replace. The older inbox presets opt projects in the same way for parity.

Home's own eligibility is unchanged: its `notif

_Truncated; see [the PR](https://github.com/macro-inc/macro/pull/9114)._

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/components/app/split-layout/tests/claimed-replace.test.ts`
- `apps/web/src/features/home/persistence.test.ts`
- `apps/web/src/features/home/queries/home-results.test.ts`
- `apps/web/src/features/home/work-feed/home-scope.test.ts`
- `apps/web/src/features/next-soup/utils.test.ts`
- `crates/item_filters/src/ast/tests.rs`
- `crates/soup/src/inbound/axum_router/tests.rs`

## Prior art

_not recorded_
