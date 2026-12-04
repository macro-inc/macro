---
pr: 10590
title: "fix(projects): one full project read per view, no polling"
date: 2026-11-13
area: "projects"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/docs/graphql-normalized-cache-plan.md"
  - "apps/web/src/features/projects/context/projects-context.tsx"
  - "apps/web/src/features/projects/project-breadcrumb.tsx"
  - "apps/web/src/features/projects/project-detail.tsx"
  - "apps/web/src/features/projects/project-share.test.tsx"
  - "apps/web/src/features/projects/projects.test.tsx"
  - "apps/web/src/features/projects/queries/project-revalidation.test.ts"
  - "apps/web/src/features/projects/queries/project-revalidation.ts"
  - "apps/web/src/features/projects/queries/project-sources.ts"
  - "apps/web/src/features/projects/views/create-project.test.tsx"
  - "apps/web/src/features/projects/views/project-entity-action.test.tsx"
  - "apps/web/src/features/projects/views/project-tasks-list.test.tsx"
  - "apps/web/src/features/projects/views/project-tasks-list.tsx"
  - "apps/web/src/features/projects/views/project-workspace.test.tsx"
  - "apps/web/src/features/projects/views/project-workspace.tsx"
  - "apps/web/src/features/projects/views/projects-collection.test.tsx"
  - "apps/web/src/features/tasks-view/route-views.tsx"
  - "apps/web/src/lib/i18n/locales/en/tabs.ts"
  - "apps/web/src/lib/service-clients/service-storage/initiative.test.ts"
  - "apps/web/src/lib/service-clients/service-storage/initiative.ts"
severity: user-facing
source: enriched
---

# fix(projects): one full project read per view, no polling

[#10590](https://github.com/macro-inc/macro/pull/10590), merged 2026-11-13.

## Symptom

Opening a project sent several full reads, then repeated them every 30 seconds and on window focus.

## Root cause

The breadcrumb and Tasks section mounted their own full `Initiative` queries, and each query polled. Ensuring the description surface could also invalidate an in-flight project read.

## Fix

The project surface shares one full read with Tasks and uses `InitiativeIdentity` for breadcrumb metadata. The query path removes background polling and avoids invalidating the full project read while ensuring the description surface.

## How it was found

Production traces recorded about 312,600 full initiative calls in a week.

## Prevention

`apps/web/src/features/projects/queries/project-revalidation.test.ts`, `views/project-tasks-list.test.tsx`, `views/project-workspace.test.tsx`, and `apps/web/src/lib/service-clients/service-storage/initiative.test.ts` cover read ownership and revalidation.

## Prior art

None found.
