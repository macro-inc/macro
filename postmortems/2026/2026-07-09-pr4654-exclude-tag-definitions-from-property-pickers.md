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
source: backfilled
---

# fix(tags): exclude Tag definitions from property pickers

[#4654](https://github.com/macro-inc/macro/pull/4654), merged 2026-07-09.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

The property pickers ("Add a property…" and "Choose a property…") listed Tag-typed definitions, surfacing duplicate "Tags" rows since tags are managed through their own dedicated UI. Filter them out of the shared property selection hook alongside the existing COMPANY exclusion.

Second commit types `PropertyDefinitionDomain.valueType` as the backend `DataType` (which legitimately includes `TAG`) instead of the narrow value discriminator, dropping the casts this required and removing some dead code.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
