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
source: backfilled
---

# fix(projects): projects ui polish

[#7453](https://github.com/macro-inc/macro/pull/7453), merged 2026-10-04.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Polish project navigation and task management: show project names consistently, keep property values inside their columns, and make project tasks accessible without per-group “Load More” clicks.

## How it was found

_not recorded_

## Prevention

- `just check` passed (existing promise-style warnings in the grouped-query files).
- `NODE_OPTIONS=--max-old-space-size=8192 bun run type-check` passed.
- Project and Tasks context tests passed: 95 tests. Subsequent pagination changes passed 13 focused app tests and 6 grouped-query tests; property rendering tests also passed.
- Exercised the local app in the browser: project names/truncation, dropdown selection and dismissal, sidebar navigation/collapse, project creation shortcut, and all 20 tasks loading without Load More.
- Inspected desktop and mobile loading layouts and confirmed the description skeleton disappears when the editor is ready.

## Prior art

_not recorded_
