---
pr: 9330
title: "fix(properties): keep pill focus when property values update"
date: 2026-11-02
area: "properties"
crates:
  - "web"
paths:
  - "apps/web/src/features/entity/extractors-property/entity-key-properties.test.tsx"
  - "apps/web/src/features/entity/extractors-property/entity-key-properties.tsx"
  - "apps/web/src/features/next-soup/soup-view/views/inbox/inbox-card-layouts.test.tsx"
  - "apps/web/src/features/next-soup/soup-view/views/inbox/inbox-card-layouts.tsx"
  - "apps/web/src/features/projects/views/project-workspace.test.tsx"
  - "apps/web/src/features/projects/views/project-workspace.tsx"
  - "apps/web/src/lib/core/component/TaskPreviewProperties.test.tsx"
  - "apps/web/src/lib/core/component/TaskPropertiesPreview.tsx"
severity: user-facing
source: backfilled
---

# fix(properties): keep pill focus when property values update

[#9330](https://github.com/macro-inc/macro/pull/9330), merged 2026-11-02.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Picking a value on a project's Overview pill left keyboard focus on the page body: the pills rendered with `For` over property objects that every source emission rebuilds, so the save's emissions replaced the pill focus had just returned to. This keys them by `propertyDefinitionId`, as the task title row and side panel do, and does the same for the narrow task row pills, task preview controls and inbox task cards, which had the same bug. The task composers also rebuild their pills but are left alone: their store write remounts them before focus is restored, so the existing trigger lookup lands on the new pill.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/entity/extractors-property/entity-key-properties.test.tsx`
- `apps/web/src/features/next-soup/soup-view/views/inbox/inbox-card-layouts.test.tsx`
- `apps/web/src/features/projects/views/project-workspace.test.tsx`
- `apps/web/src/lib/core/component/TaskPreviewProperties.test.tsx`

## Prior art

_not recorded_
