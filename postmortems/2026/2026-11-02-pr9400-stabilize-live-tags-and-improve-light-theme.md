---
pr: 9400
title: "fix(tasks): stabilize live tags and improve light-theme contrast"
date: 2026-11-02
area: "tasks"
crates:
  - "web"
paths:
  - "apps/web/src/components/icon/system/README.md"
  - "apps/web/src/components/priority-collapse/PriorityCollapseOverflowSensor.tsx"
  - "apps/web/src/components/priority-collapse/README.md"
  - "apps/web/src/components/priority-collapse/createPriorityCollapser.test.ts"
  - "apps/web/src/components/priority-collapse/createPriorityCollapser.ts"
  - "apps/web/src/features/property/README.md"
  - "apps/web/src/features/property/tags/EntityRowTags.tsx"
  - "apps/web/src/features/property/tags/tag-sets-context.test.tsx"
  - "apps/web/src/features/tasks-view/AGENTS.md"
  - "apps/web/src/features/tasks-view/components/task-board-property.tsx"
  - "apps/web/src/features/tasks-view/components/task-list/TaskGridLayout.tsx"
  - "apps/web/src/features/theme/utils/themeColorTokens.ts"
  - "apps/web/src/index.css"
  - "apps/web/src/lib/queries/properties/entity.test.tsx"
  - "apps/web/src/lib/queries/properties/entity.ts"
  - "apps/web/src/lib/queries/soup/property-queries.test.ts"
  - "apps/web/src/lib/queries/soup/property-queries.ts"
  - "docs/agent-guide/tasks.md"
severity: user-facing
source: enriched
---

# fix(tasks): stabilize live tags and improve light-theme contrast

[#9400](https://github.com/macro-inc/macro/pull/9400), merged 2026-11-02.

## Symptom

New task tags could crowd the row title until resize. Live updates could replace an open tag picker or cause duplicate reads.

## Root cause

Overflow expansion did not reclaim space for the title cap, and tag update paths could rebuild picker state and refetch cache-maintained lists.

## Fix

The priority-collapse sensor allows the title cap to reclaim space on expansion. Tag state preserves picker identity and refreshes dependent data according to the write transport. The task UI also adjusts light-theme status and due-date contrast.

## How it was found

_not recorded_

## Prevention

`apps/web/src/components/priority-collapse/createPriorityCollapser.test.ts`, `features/property/tags/tag-sets-context.test.tsx`, and the property query tests add coverage for overflow, live pickers, and refresh behavior.

## Prior art

None found.
