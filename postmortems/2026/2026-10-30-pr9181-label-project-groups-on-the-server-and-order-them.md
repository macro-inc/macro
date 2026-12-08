---
pr: 9181
title: "fix(tasks): label project groups on the server and order them by name"
date: 2026-10-30
area: "tasks"
crates:
  - "complete_graph"
  - "databases_sql"
  - "graphql_initiative"
  - "graphql_soup"
  - "soup"
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/tasks-view/AGENTS.md"
  - "apps/web/src/features/tasks-view/browser-test/project-grouping.tsx"
  - "apps/web/src/features/tasks-view/components/task-list/TaskGroupHeader.tsx"
  - "apps/web/src/features/tasks-view/queries/task-board-queries.test.ts"
  - "apps/web/src/features/tasks-view/queries/task-board-queries.ts"
  - "apps/web/src/features/tasks-view/queries/task-board.ts"
  - "apps/web/src/features/tasks-view/views/task-gantt-view.tsx"
  - "apps/web/src/lib/queries/database-sql/graphql-source.test.ts"
  - "apps/web/src/lib/queries/soup/graphql/create-grouped-soup-live-query.test.ts"
  - "apps/web/src/lib/queries/soup/graphql/grouped-local-projection.benchmark.ts"
  - "apps/web/src/lib/queries/soup/graphql/grouped-local-projection.test.ts"
  - "apps/web/src/lib/queries/soup/graphql/grouped-local-projection.ts"
  - "apps/web/src/lib/queries/soup/graphql/grouped-projection.test.ts"
  - "apps/web/src/lib/queries/soup/graphql/grouped-projection.ts"
  - "apps/web/src/lib/queries/soup/grouped/api.test.ts"
  - "apps/web/src/lib/queries/soup/grouped/api.ts"
  - "apps/web/src/lib/queries/soup/grouped/reconciliation.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql/generated/graphql.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql/group-soup.graphql"
  - "crates/complete_graph/src/schema/test.rs"
  - "crates/databases_sql/src/row_source/test.rs"
  - "crates/databases_sql/src/test_support.rs"
  - "crates/graphql_initiative/src/test/soup.rs"
  - "crates/graphql_soup/src/loaders/test.rs"
  - "crates/graphql_soup/src/objects.rs"
  - "crates/graphql_soup/src/resolvers.rs"
  - "crates/soup/AGENTS.md"
  - "crates/soup/src/domain/models/grouping.rs"
  - "crates/soup/src/domain/models/grouping/test.rs"
  - "crates/soup/src/domain/ports.rs"
  - "crates/soup/src/domain/service.rs"
  - "crates/soup/src/inbound/axum_router.rs"
  - "crates/soup/src/inbound/axum_router/tests.rs"
  - "crates/soup/src/outbound/pg_soup_repo/grouping/test/project.rs"
  - "crates/soup/src/outbound/pg_soup_repo/grouping/test/project.sql"
  - "docs/agent-guide/tasks.md"
  - "static_assets/schema.graphql"
severity: user-facing
source: enriched
---

# fix(tasks): label project groups on the server and order them by name

[#9181](https://github.com/macro-inc/macro/pull/9181), merged 2026-10-30.

## Symptom

Task groups organized by Project could show Loading or raw IDs as scrolling remounted list headers, board columns or Gantt groups.

## Root cause

Grouped responses carried initiative IDs, so each mounted consumer fetched the authorized project label independently.

## Fix

Resolve readable project names in the grouped backend response and sort by name with No Project last. Preserve labels in the local grouping projection and use identity lookup only for groups still labeled by key.

## How it was found

_not recorded_

## Prevention

Add project grouping coverage in `crates/soup/src/outbound/pg_soup_repo/grouping/test/project.rs` and `crates/graphql_initiative/src/test/soup.rs`. Update cached grouping tests in `lib/queries/soup/graphql/grouped-local-projection.test.ts` and board tests in `features/tasks-view/queries/task-board-queries.test.ts`.

## Prior art

- [#8983](https://github.com/macro-inc/macro/pull/8983): Added grouping tasks by the Project property.
