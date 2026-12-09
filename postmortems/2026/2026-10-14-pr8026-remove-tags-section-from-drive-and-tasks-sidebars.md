---
pr: 8026
title: "fix(sidebar): remove tags section from drive and tasks sidebars"
date: 2026-10-14
area: "sidebar"
crates:
  - "web"
paths:
  - "apps/web/src/features/drive-view/core/types.ts"
  - "apps/web/src/features/drive-view/filters/use-drive-filters.test.tsx"
  - "apps/web/src/features/drive-view/primitives/drive-route-state.ts"
  - "apps/web/src/features/drive-view/primitives/drive-state.ts"
  - "apps/web/src/features/drive-view/queries/drive-databases.test.ts"
  - "apps/web/src/features/drive-view/views/drive-sidebar.tsx"
  - "apps/web/src/features/tasks-view/components/TasksControls.tsx"
  - "apps/web/src/features/tasks-view/components/TasksSidebar.tsx"
  - "apps/web/src/features/tasks-view/tour.ts"
  - "docs/AGENT_GUIDE/surfaces.md"
  - "docs/AGENT_GUIDE/tasks.md"
  - "docs/AGENT_GUIDE/view-tours.md"
severity: user-facing
source: enriched
---

# fix(sidebar): remove tags section from drive and tasks sidebars

[#8026](https://github.com/macro-inc/macro/pull/8026), merged 2026-10-14.

## Symptom

Drive and Tasks displayed duplicate tag-filter entry points in the sidebar and Filter menu.

## Root cause

Both view sidebars still rendered `SidebarTagsSection` after tag filtering was available from the view header.

## Fix

`DriveSidebarContent` and `TasksSidebar` remove the section, and Drive drops its saved `tagsOpen` state. The Tasks feature tour targets the list header's Filter button.

## How it was found

A user pointed out the redundant sidebar section.

## Prevention

`apps/web/src/features/drive-view/filters/use-drive-filters.test.tsx` and `queries/drive-databases.test.ts` remove the obsolete state field from fixtures.

## Prior art

None found.
