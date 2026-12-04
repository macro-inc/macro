---
pr: 8983
title: "fix(tasks): group tasks by their project property"
date: 2026-10-29
area: "tasks"
crates:
  - "graphql_soup"
  - "soup"
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/tasks-view/AGENTS.md"
  - "apps/web/src/features/tasks-view/browser-test/project-grouping.browser.e2e.ts"
  - "apps/web/src/features/tasks-view/browser-test/project-grouping.html"
  - "apps/web/src/features/tasks-view/browser-test/project-grouping.tsx"
  - "apps/web/src/features/tasks-view/components/task-list/TaskGroupHeader.tsx"
  - "apps/web/src/features/tasks-view/queries/task-query.test.ts"
  - "apps/web/src/features/tasks-view/queries/task-query.ts"
  - "apps/web/src/lib/queries/soup/graphql/grouped-local-projection.test.ts"
  - "apps/web/src/lib/queries/soup/graphql/grouped-local-projection.ts"
  - "apps/web/src/lib/queries/soup/grouped/api.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql/generated/graphql.ts"
  - "crates/graphql_soup/AGENTS.md"
  - "crates/graphql_soup/src/inputs.rs"
  - "crates/soup/AGENTS.md"
  - "crates/soup/src/domain/models/grouping.rs"
  - "crates/soup/src/outbound/pg_soup_repo/grouping.rs"
  - "crates/soup/src/outbound/pg_soup_repo/grouping/test.rs"
  - "crates/soup/src/outbound/pg_soup_repo/grouping/test/project.rs"
  - "crates/soup/src/outbound/pg_soup_repo/grouping/test/project.sql"
  - "docs/agent-guide/tasks.md"
  - "docs/design/initiatives-projects.md"
  - "static_assets/schema.graphql"
severity: user-facing
source: backfilled
---

# fix(tasks): group tasks by their project property

[#8983](https://github.com/macro-inc/macro/pull/8983), merged 2026-10-29.

## Symptom

_not recorded_

## Root cause

Grouping tasks by Project used the legacy folder ID, so tasks appeared in
No Project even when their Project column had a value.

MACRO-01a17a88-c010-7812-968f-853af01aed2e

## Fix

- Reuse the system Project property's canonical entity assignments for Soup
  grouping, counts, and per-group pagination. Project keys identify initiatives.
- Align REST and GraphQL live regrouping with the same property, and resolve
  task group headers through the existing authorized project identity query.
- Preserve the No Project label and existing folder filters. Keep Board's
  explicit property grouping because its columns use property editing.
- Add database coverage for two projects, an unassigned task, conflicting folder
  IDs, and a stale DOCUMENT assignment. Add a component browser regression
  using production grouping and headers over synthetic tasks, including touch
  input, collapse, and clearing/restoring the Project property.
- Refresh the grouping documentation and generated GraphQL descriptions.

The screenshots show the component regression harness with synthetic tasks and
production grouping and header components.

Before:



After:



Touch phone:

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/tasks-view/browser-test/project-grouping.browser.e2e.ts`
- `apps/web/src/features/tasks-view/browser-test/project-grouping.html`
- `apps/web/src/features/tasks-view/browser-test/project-grouping.tsx`
- `apps/web/src/features/tasks-view/queries/task-query.test.ts`
- `apps/web/src/lib/queries/soup/graphql/grouped-local-projection.test.ts`

## Prior art

_not recorded_
