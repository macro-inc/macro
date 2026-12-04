---
pr: 11922
title: "fix(property): offer only the properties a record can take"
date: 2026-11-23
area: "property"
crates:
  - "web"
paths:
  - "apps/web/src/features/property/README.md"
  - "apps/web/src/features/property/editor/PropertyEditorModal.test.tsx"
  - "apps/web/src/features/property/editor/PropertyEditorModal.tsx"
  - "apps/web/src/features/property/editor/hooks/useAllProperties.ts"
  - "apps/web/src/features/property/side-panel/properties/EntityPropertiesSection.tsx"
  - "docs/agent-guide/crm.md"
severity: user-facing
source: backfilled
---

# fix(property): offer only the properties a record can take

[#11922](https://github.com/macro-inc/macro/pull/11922), merged 2026-11-23.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

The Add property list showed every property definition, so a contact offered Stage, Owner and Revenue and a company offered task-only properties, and picking one ended in "Failed to add property". When every selected item has one entity type, the list now asks the properties service for that type (`for_entity_type`, the server's existing applicability rule that the create dialog already uses), and the Properties panel reads the same list for its entity so the picker opens with it loaded; mixed selections still list everything.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/property/editor/PropertyEditorModal.test.tsx`

## Prior art

_not recorded_
