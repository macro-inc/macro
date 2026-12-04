---
pr: 11545
title: "fix(property): keep references the user didn't touch when editing a multi-entity value"
date: 2026-11-20
area: "property"
crates:
  - "web"
paths:
  - "apps/web/src/features/property/README.md"
  - "apps/web/src/features/property/core/Root.test.tsx"
  - "apps/web/src/features/property/core/Root.tsx"
  - "apps/web/src/features/property/editor/entity-property-editor.tsx"
  - "apps/web/src/features/property/editors/popover/EntityEditor.tsx"
  - "apps/web/src/features/property/side-panel/properties/EntityCollectionProperty.test.tsx"
  - "apps/web/src/features/property/side-panel/properties/EntityCollectionProperty.tsx"
  - "apps/web/src/features/property/utils/copy-entity-references.ts"
severity: user-facing
source: enriched
---

# fix(property): keep references the user didn't touch when editing a multi-entity value

[#11545](https://github.com/macro-inc/macro/pull/11545), merged 2026-11-20.

## Symptom

Removing one chip and then adding a reference in a multi-entity property could silently drop an untouched reference.

## Root cause

Collection and picker state retained reactive list item objects. A query update reused those objects for different references after the removal shifted their positions.

## Fix

`copy-entity-references` snapshots references before state retains them. `Root.tsx`, `entity-property-editor.tsx`, and `EntityEditor.tsx` use the copies for pending values and staged selection.

## How it was found

API responses still contained the expected references after removal, which localized the loss to the client.

## Prevention

`property/core/Root.test.tsx` and `EntityCollectionProperty.test.tsx` cover retention across query updates.

## Prior art

None found.
