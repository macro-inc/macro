---
pr: 11542
title: "fix(property): open a collection chip's item instead of its picker"
date: 2026-11-20
area: "property"
crates:
  - "web"
paths:
  - "apps/web/src/features/property/README.md"
  - "apps/web/src/features/property/component/EntityLinkPill.test.tsx"
  - "apps/web/src/features/property/component/EntityLinkPill.tsx"
  - "apps/web/src/features/property/component/propertyValue/EntityIcon.tsx"
  - "apps/web/src/features/property/composed/PropertyDisplay.tsx"
  - "apps/web/src/features/property/extractors/PropertyAddButton.tsx"
  - "apps/web/src/features/property/extractors/PropertyRemoveButton.tsx"
  - "apps/web/src/features/property/extractors/index.ts"
  - "apps/web/src/features/property/hooks/usePropertyEntityLink.ts"
  - "apps/web/src/features/property/property.ts"
  - "apps/web/src/features/property/side-panel/properties/EntityCollectionProperty.chips.test.tsx"
  - "apps/web/src/features/property/side-panel/properties/EntityCollectionProperty.test.tsx"
  - "apps/web/src/features/property/side-panel/properties/EntityCollectionProperty.tsx"
  - "apps/web/src/features/property/side-panel/properties/EntityPropertiesSection.test.tsx"
  - "apps/web/src/features/property/side-panel/properties/EntityPropertiesSection.tsx"
  - "docs/agent-guide/ui-conventions.md"
severity: user-facing
source: enriched
---

# fix(property): open a collection chip's item instead of its picker

[#11542](https://github.com/macro-inc/macro/pull/11542), merged 2026-11-20.

## Symptom

Clicking most collection-property chips opened the property picker or did nothing for read-only viewers.

## Root cause

Only documents and tasks had navigable previews. Other chip types used the collection edit trigger as their click action.

## Fix

Share entity navigation through `usePropertyEntityLink.ts` and `EntityLinkPill.tsx`. Give the chip name navigation and use the row's Add control and per-chip Remove control for editing.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/property/component/EntityLinkPill.test.tsx` covers property entity navigation.

## Prior art

None found.
