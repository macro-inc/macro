---
pr: 12768
title: "fix(projects): open a database row from Referenced by at the row"
date: 2026-12-01
area: "projects"
crates:
  - "web"
paths:
  - "apps/web/src/components/app/split-layout/split-router/legacy-route.test.ts"
  - "apps/web/src/features/block-database/component/Block.tsx"
  - "apps/web/src/features/block-database/database-route.ts"
  - "apps/web/src/features/block-database/primitives/view-selection.test.ts"
  - "apps/web/src/features/block-database/primitives/view-selection.ts"
  - "apps/web/src/features/projects/open-project-reference.test.ts"
  - "apps/web/src/features/projects/open-project-reference.ts"
  - "docs/agent-guide/databases.md"
  - "docs/agent-guide/navigation.md"
  - "docs/agent-guide/tasks.md"
severity: user-facing
source: enriched
---

# fix(projects): open a database row from Referenced by at the row

[#12768](https://github.com/macro-inc/macro/pull/12768), merged 2026-12-01.

## Symptom

Opening a database row from a project's Referenced By list opened the database without locating the row.

## Root cause

`openWithSplit` dropped content parameters, and the in-place open could lose its registered block handle before targeting the row.

## Fix

`database-route.ts` carries the row ID in validated route search. The database consumes it through the related-record path, and `open-project-reference.ts` uses the route for both in-place and split opens.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/projects/open-project-reference.test.ts`, `apps/web/src/features/block-database/primitives/view-selection.test.ts`, and `apps/web/src/components/app/split-layout/split-router/legacy-route.test.ts` cover row routing and selection.

## Prior art

- [#10767](https://github.com/macro-inc/macro/pull/10767): Added route support for opening a specific database table or view.
