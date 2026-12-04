---
pr: 9124
title: "fix(properties): show a picked value while its save runs"
date: 2026-10-30
area: "properties"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-md/component/InlinePropertyValue.tsx"
  - "apps/web/src/features/entity/extractors-property/entity-key-properties.tsx"
  - "apps/web/src/features/next-soup/soup-view/views/tasks/list-property-value.tsx"
  - "apps/web/src/features/projects/views/project-workspace.tsx"
  - "apps/web/src/features/property/README.md"
  - "apps/web/src/features/property/component/ListPropertyValue.test.tsx"
  - "apps/web/src/features/property/component/ListPropertyValue.tsx"
  - "apps/web/src/features/property/component/PropertyValuePill.tsx"
  - "apps/web/src/features/property/composed/PropertyDisplay.tsx"
  - "apps/web/src/features/property/core/Root.test.tsx"
  - "apps/web/src/features/property/core/Root.tsx"
  - "apps/web/src/features/property/core/context.ts"
  - "apps/web/src/features/property/editors/hooks/useBooleanEditor.ts"
  - "apps/web/src/features/property/editors/hooks/useInlineEditor.ts"
  - "apps/web/src/features/property/editors/inline/InlineLinkEditor.tsx"
  - "apps/web/src/features/property/editors/popover/DateEditor.tsx"
  - "apps/web/src/features/property/editors/popover/DateRangeEditor.tsx"
  - "apps/web/src/features/property/editors/popover/EntityEditor.tsx"
  - "apps/web/src/features/property/editors/popover/SelectEditor.test.tsx"
  - "apps/web/src/features/property/editors/popover/SelectEditor.tsx"
  - "apps/web/src/features/property/extractors/PropertyRemoveButton.tsx"
  - "apps/web/src/features/property/side-panel/properties/EntityPropertiesSection.tsx"
  - "apps/web/src/features/property/utils/transforms.ts"
  - "apps/web/src/features/tasks-view/components/task-board-property.tsx"
  - "apps/web/src/lib/core/component/TaskPreviewProperties.test.tsx"
  - "apps/web/src/lib/core/component/TaskPropertiesPreview.tsx"
severity: user-facing
source: backfilled
---

# fix(properties): show a picked value while its save runs

[#9124](https://github.com/macro-inc/macro/pull/9124), merged 2026-10-30.

## Symptom

_not recorded_

## Root cause

Picking a priority (or any property) on a task page closed the menu at once, but the chip kept the old value until the normalized cache projected the optimistic layer back to the live `EntityProperties` query. On dev with GraphQL Soup on, a build of `main` changed the chip 85–153 ms after each click; the deployed dev bundle took 264–360 ms. Every save also forced a `network-only` refetch of `EntityProperties` (editor `onRefresh`), which only read back what was just written and queued ahead of the next change.

## Fix

`Property.Root` now owns the pick. Its context property overlays the saved values on the source property from the moment an editor saves until the save settles, then keeps it until the source emits a newer property. A failed save drops it, and an older save settling never clears a newer pick.

```
click ──► Root pending { value }            chip shows pick (same frame)
            │ save in flight: kept through any source emission
save ok ──► pending { value, base: source } kept until the source emits again
save err ─► pending cleared                 chip shows the source (rolled back)
```

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/property/component/ListPropertyValue.test.tsx`
- `apps/web/src/features/property/core/Root.test.tsx`
- `apps/web/src/features/property/editors/popover/SelectEditor.test.tsx`
- `apps/web/src/lib/core/component/TaskPreviewProperties.test.tsx`

## Prior art

_not recorded_
