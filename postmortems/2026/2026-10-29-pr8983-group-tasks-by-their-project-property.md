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
source: enriched
---

# fix(tasks): group tasks by their project property

[#8983](https://github.com/macro-inc/macro/pull/8983), merged 2026-10-29.

## Symptom

Grouping tasks by Project could put a task in No Project even when its Project column was filled.

## Root cause

Soup grouping read the legacy folder ID instead of the canonical entity assignment for the system Project property.

## Fix

The Soup repository groups, counts, and pages by the Project property. The web cache projects the same assignment, and `TaskGroupHeader.tsx` resolves the authorized project name.

## How it was found

_not recorded_

## Prevention

`crates/soup/src/outbound/pg_soup_repo/grouping/test/project.rs` covers mismatched folders and stale assignments. `apps/web/src/features/tasks-view/browser-test/project-grouping.browser.e2e.ts` covers task group headers.

## Prior art

None found.
