---
pr: 7453
title: "fix(projects): projects ui polish"
date: 2026-10-04
area: "projects"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-md/component/InlinePropertyValue.tsx"
  - "apps/web/src/features/projects/components/project-skeletons.tsx"
  - "apps/web/src/features/projects/project-description.tsx"
  - "apps/web/src/features/projects/project-detail.tsx"
  - "apps/web/src/features/projects/projects.tsx"
  - "apps/web/src/features/projects/queries/project-soup.test.ts"
  - "apps/web/src/features/projects/queries/project-tasks.test.ts"
  - "apps/web/src/features/projects/queries/project-tasks.ts"
  - "apps/web/src/features/projects/views/add-project-tasks.test.tsx"
  - "apps/web/src/features/projects/views/add-project-tasks.tsx"
  - "apps/web/src/features/projects/views/project-tasks-list.tsx"
  - "apps/web/src/features/projects/views/project-workspace.tsx"
  - "apps/web/src/features/projects/views/projects-sidebar.test.tsx"
  - "apps/web/src/features/projects/views/projects-sidebar.tsx"
  - "apps/web/src/features/property/component/ListPropertyValue.test.tsx"
  - "apps/web/src/features/property/component/ListPropertyValue.tsx"
  - "apps/web/src/features/property/component/PropertyValuePill.tsx"
  - "apps/web/src/features/property/extractors/PropertyTooltip.tsx"
  - "apps/web/src/features/tasks-view/components/TasksSidebar.tsx"
  - "apps/web/src/features/tasks-view/queries/automatic-task-pagination.test.ts"
  - "apps/web/src/features/tasks-view/queries/automatic-task-pagination.ts"
  - "apps/web/src/features/tasks-view/queries/use-tasks-query.test.ts"
  - "apps/web/src/features/tasks-view/queries/use-tasks-query.ts"
  - "apps/web/src/lib/core/collab-surface/CollabMarkdownEditor.tsx"
  - "apps/web/src/lib/queries/create-infinite-queries.ts"
  - "apps/web/src/lib/queries/soup/grouped/graphql/create-graphql-grouped-soup-queries.test.ts"
  - "apps/web/src/lib/queries/soup/grouped/graphql/create-graphql-grouped-soup-queries.ts"
  - "docs/AGENT_GUIDE/tasks.md"
severity: user-facing
source: enriched
---

# fix(projects): projects ui polish

[#7453](https://github.com/macro-inc/macro/pull/7453), merged 2026-10-04.

## Symptom

Project views could display raw project references, allow property text to overrun columns, and require repeated Load More clicks in task groups.

## Root cause

_not recorded_

## Fix

Project and task views resolve project names, constrain long property values, and add loading skeletons. The project task query automatically drains group pages with safeguards against duplicate requests and stale results.

## How it was found

_not recorded_

## Prevention

`features/projects/queries/project-soup.test.ts`, `project-tasks.test.ts`, and the project sidebar and add-tasks tests update coverage.

## Prior art

- [#7384](https://github.com/macro-inc/macro/pull/7384): Updated task project assignment from these views.
