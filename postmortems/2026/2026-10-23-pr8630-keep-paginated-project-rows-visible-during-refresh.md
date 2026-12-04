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
source: backfilled
---

# fix(tasks): keep paginated project rows visible during refresh

[#8630](https://github.com/macro-inc/macro/pull/8630), merged 2026-10-23.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

- Rebuild loaded group pages from refreshed cursors and replace their owners only when the replacement chain is ready. Keep existing rows on failure and cancel obsolete work when projects, filters, accounts, or cache generations change.
- Preserve the depth of an in-flight load-more request and avoid restarting automatic pagination during the first initial response.
- Keep task and mutation refresh callers from clearing grouped pages first; explicit refresh waits for the replacement pages.
- Add regressions, refresh tracing, and updated query/task guidance.

[Desktop and phone browser proof](https://gab-dev.tail90e751.ts.net/project-task-refresh-proof/) uses the real grouped query, automatic pagination, and ListViewport with synthetic responses. The last row remains the same DOM node throughout delayed refreshes.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/queries/soup/graphql/create-grouped-soup-live-query.test.ts`
- `apps/web/src/lib/queries/soup/items.transport-refetch.test.ts`

## Prior art

_not recorded_
