---
pr: 4654
title: "fix(tags): exclude Tag definitions from property pickers"
date: 2026-07-09
area: "tags"
crates: []
paths:
  - "js/app/packages/app/component/property-edit-modal/PropertyEditorModal.tsx"
  - "js/app/packages/property/src/hooks/usePropertySelection.ts"
  - "js/app/packages/property/src/types.ts"
  - "js/app/packages/property/src/utils/PropertyDataTypeIcon.tsx"
  - "js/app/packages/property/src/utils/transforms.ts"
severity: user-facing
source: enriched
---

# fix(tags): exclude Tag definitions from property pickers

[#4654](https://github.com/macro-inc/macro/pull/4654), merged 2026-07-09.

## Symptom

Property pickers showed duplicate Tags rows even though tags had their own controls.

## Root cause

`usePropertySelection.ts` did not exclude `TAG` definitions, and `PropertyDefinitionDomain.valueType` incorrectly narrowed the backend's `DataType`.

## Fix

Filter out `TAG` definitions in `usePropertySelection` and guard the value editor against them. Use `DataType` for property definitions and remove the casts in `property/src/utils/transforms.ts`.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
