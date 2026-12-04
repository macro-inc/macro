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
source: backfilled
---

# fix(tasks): label project groups on the server and order them by name

[#9181](https://github.com/macro-inc/macro/pull/9181), merged 2026-10-30.

## Symptom

_not recorded_

## Root cause

Grouping tasks by Project labeled each group with its initiative id. Status and priority groups carry option ids the client already knows, but a project's name lives on another entity, so every header, Gantt group, and board column resolved it with its own authorized identity query. A virtualized list remounts those components on every scroll, so each scroll issued the identity requests again and the labels fell back to "Loading…" while they answered: on a large list grouped by Project, 18 s of scrolling issued 31 `InitiativeIdentity` requests and flipped headers to "Loading…" 42 times. Project groups also sorted by id, so their order looked random, and the board spelled its empty column differently from the list.

## Fix

The server knows which initiatives the viewer can read, so it names each project group where it builds the group, and the client's local grouping projection carries that name through optimistic moves the same way it already mirrors membership. The identity query stays only as the fallback for a group the server has not named yet.

```
GroupSoup / grouped REST ─► project keys ─► project_group_labels(viewer, keys)
                                             (access-checked initiative read)
        bin.label / group meta label = initiative name, or the key when unreadable
client ─► normalized cache ─► local grouping projection keeps each bin's label
       ─► header / Gantt / board: label ≠ key ? show it : identity read
```

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/tasks-view/browser-test/project-grouping.tsx`
- `apps/web/src/features/tasks-view/queries/task-board-queries.test.ts`
- `apps/web/src/lib/queries/database-sql/graphql-source.test.ts`
- `apps/web/src/lib/queries/soup/graphql/create-grouped-soup-live-query.test.ts`
- `apps/web/src/lib/queries/soup/graphql/grouped-local-projection.test.ts`
- `apps/web/src/lib/queries/soup/graphql/grouped-projection.test.ts`
- `apps/web/src/lib/queries/soup/grouped/api.test.ts`
- `crates/databases_sql/src/test_support.rs`
- `crates/soup/src/inbound/axum_router/tests.rs`

## Prior art

_not recorded_
