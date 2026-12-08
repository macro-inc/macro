---
pr: 8630
title: "fix(tasks): keep paginated project rows visible during refresh"
date: 2026-10-23
area: "tasks"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/docs/graphql-normalized-cache-plan.md"
  - "apps/web/src/features/tasks-view/queries/use-tasks-query.ts"
  - "apps/web/src/lib/queries/soup/graphql/create-grouped-soup-live-query.test.ts"
  - "apps/web/src/lib/queries/soup/graphql/create-grouped-soup-live-query.ts"
  - "apps/web/src/lib/queries/soup/graphql/grouped-items.ts"
  - "apps/web/src/lib/queries/soup/items.transport-refetch.test.ts"
  - "apps/web/src/lib/queries/soup/items.ts"
  - "docs/agent-guide/soup-live-updates.md"
  - "docs/agent-guide/tasks.md"
severity: user-facing
source: enriched
---

# fix(tasks): keep paginated project rows visible during refresh

[#8630](https://github.com/macro-inc/macro/pull/8630), merged 2026-10-23.

## Symptom

Refreshing a project could briefly drop loaded tasks while the displayed group count stayed the same.

## Root cause

`create-grouped-soup-live-query.ts` discarded continuation pages as soon as the initial grouped response refreshed.

## Fix

The GraphQL query rebuilds continuation pages from the new cursor before replacing the active pages. It retains the old rows on failure and cancels the rebuild when the query scope changes.

## How it was found

A project refresh report showed the eleventh completed task disappearing despite the unchanged count.

## Prevention

`apps/web/src/lib/queries/soup/graphql/create-grouped-soup-live-query.test.ts` and `apps/web/src/lib/queries/soup/items.transport-refetch.test.ts` cover refresh and pagination behavior.

## Prior art

None found.
