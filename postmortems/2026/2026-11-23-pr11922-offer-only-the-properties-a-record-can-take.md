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
source: enriched
---

# fix(property): offer only the properties a record can take

[#11922](https://github.com/macro-inc/macro/pull/11922), merged 2026-11-23.

## Symptom

Add property offered fields a record could not accept, then failed when a user selected one.

## Root cause

The picker fetched every visible property definition without the service's entity-type constraint.

## Fix

`PropertyEditorModal.tsx` passes the common selected entity type to `useAllProperties`, and the side panel preloads that same list. Mixed selections continue to show the broader list.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/property/editor/PropertyEditorModal.test.tsx` checks applicability filtering.

## Prior art

None found.
