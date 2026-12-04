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
source: backfilled
---

# fix(tasks): stabilize live tags and improve light-theme contrast

[#9400](https://github.com/macro-inc/macro/pull/9400), merged 2026-11-02.

## Symptom

_not recorded_

## Root cause

Newly added task tags can crowd the title until the row is resized. Tag
updates can also replace an open picker or trigger redundant list reads.
Light-theme task status and due-date colors need clearer contrast.

## Fix

- Recalculate tag overflow after edits and preserve fitting controls when
  an expansion attempt fails.
- Keep tag pickers stable through live updates and resume overflow when
  an active picker trigger disappears.
- Avoid rereading cache-maintained lists after successful bulk tag writes,
  while refreshing dependent lists using the write's actual transport.
- Refine the light-theme In Progress color and darken task due-date
  warnings without changing global warning colors.
- Add regression coverage and update task, property, and overflow guidance.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/components/priority-collapse/createPriorityCollapser.test.ts`
- `apps/web/src/features/property/tags/tag-sets-context.test.tsx`
- `apps/web/src/lib/queries/properties/entity.test.tsx`
- `apps/web/src/lib/queries/soup/property-queries.test.ts`

## Prior art

_not recorded_
