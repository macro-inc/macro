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
source: enriched
---

# fix(soup): optimistic batch updating of properties

[#2668](https://github.com/macro-inc/macro/pull/2668), merged 2026-04-20.

## Symptom

Batch property edits did not immediately update the properties shown on the affected entities.

## Root cause

The bulk save path in `queries/properties/entity.ts` lacked the optimistic entity update used for property changes.

## Fix

Apply optimistic transactions in `useBulkSaveEntityPropertiesMutation` and roll them back in reverse order on failure. Route the properties panel, Markdown front matter, and entity property editors through the same bulk mutation.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
