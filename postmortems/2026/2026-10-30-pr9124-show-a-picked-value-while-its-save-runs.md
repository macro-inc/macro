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
source: enriched
---

# fix(properties): show a picked value while its save runs

[#9124](https://github.com/macro-inc/macro/pull/9124), merged 2026-10-30.

## Symptom

After a user picked a property value, the menu closed while the chip still showed the old value.

## Root cause

The chip waited for the normalized cache to project the write back to its query. The editor also issued an extra network-only refresh after saving.

## Fix

`Property.Root` overlays the new value immediately, rolls it back on failure, and clears it only when the matching save and a newer source property allow it. The list and inline consumers render the context value and drop the redundant editor refresh.

## How it was found

Dev measurements showed an 85–153 ms lag on main and 264–360 ms on the deployed bundle.

## Prevention

`apps/web/src/features/property/core/Root.test.tsx`, `apps/web/src/features/property/component/ListPropertyValue.test.tsx`, and `apps/web/src/features/property/editors/popover/SelectEditor.test.tsx` update value and editor coverage.

## Prior art

None found.
