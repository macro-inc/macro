---
pr: 2668
title: "fix(soup): optimistic batch updating of properties"
date: 2026-04-20
area: "soup"
crates: []
paths:
  - "js/app/biome.jsonc"
  - "js/app/packages/app/component/property-edit-modal/PropertyEditorModal.tsx"
  - "js/app/packages/app/component/property-edit-modal/hooks/useSaveProperties.ts"
  - "js/app/packages/block-md/component/FrontMatterProperties.tsx"
  - "js/app/packages/core/component/Properties/PropertiesView.tsx"
  - "js/app/packages/entity/src/extractors-property/entity-key-properties.tsx"
  - "js/app/packages/queries/properties/entity.ts"
severity: user-facing
source: backfilled
---

# fix(soup): optimistic batch updating of properties

[#2668](https://github.com/macro-inc/macro/pull/2668), merged 2026-04-20.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

- fix batch property update to optimistically update property on entity
- remove unused set task status completed logic
- chg all prev update references to just use bulk update

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
