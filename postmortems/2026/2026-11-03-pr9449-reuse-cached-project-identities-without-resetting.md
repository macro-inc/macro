---
pr: 9449
title: "fix(tasks): reuse cached project identities without resetting scroll"
date: 2026-11-03
area: "tasks"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/docs/graphql-normalized-cache-plan.md"
  - "apps/web/src/features/entity/README.md"
  - "apps/web/src/features/entity/components/ProjectBreadCrumb.test.ts"
  - "apps/web/src/features/entity/components/ProjectBreadCrumb.tsx"
  - "apps/web/src/features/projects/projects.test.tsx"
  - "apps/web/src/features/projects/queries/project-identity.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql-soup.ts"
  - "docs/agent-guide/tasks.md"
severity: user-facing
source: enriched
---

# fix(tasks): reuse cached project identities without resetting scroll

[#9449](https://github.com/macro-inc/macro/pull/9449), merged 2026-11-03.

## Symptom

Scrolling could refetch project names as virtualized rows remounted, and loading folder metadata could reset the parent list's scroll position.

## Root cause

Project identity reads did not reuse complete shared normalized records. A pending folder preview read could suspend the parent list.

## Fix

Project identities read cache-first through the shared initiative resolver and retain a network path for misses. Folder previews keep pending metadata within the row's loading state.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/entity/components/ProjectBreadCrumb.test.ts` and `apps/web/src/features/projects/projects.test.tsx` cover cached identities and pending row metadata.

## Prior art

None found.
