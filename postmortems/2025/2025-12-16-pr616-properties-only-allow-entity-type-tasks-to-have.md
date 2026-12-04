---
pr: 616
title: "fix [properties] - only allow entity type tasks to have parent and subtask properties"
date: 2025-12-16
area: "unknown"
crates: []
paths:
  - "js/app/packages/core/component/Properties/component/modal/SelectPropertyModal.tsx"
  - "js/app/packages/core/component/Properties/hooks/usePropertySelection.ts"
  - "js/app/packages/service-clients/service-properties/client.ts"
  - "js/app/packages/service-clients/service-properties/generated/schemas/listPropertiesParams.ts"
  - "js/app/packages/service-clients/service-properties/generated/schemas/listPropertiesQuery.ts"
  - "js/app/packages/service-clients/service-properties/generated/schemas/listPropertiesQueryForEntityType.ts"
  - "js/app/packages/service-clients/service-properties/generated/zod.ts"
  - "js/app/packages/service-clients/service-properties/openapi.json"
  - "rust/cloud-storage/properties_service/src/api/properties/definitions/list.rs"
  - "rust/cloud-storage/properties_service/src/api/properties/entities/set.rs"
severity: user-facing
source: backfilled
---

# fix [properties] - only allow entity type tasks to have parent and subtask properties

[#616](https://github.com/macro-inc/macro/pull/616), merged 2025-12-16.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

fix [properties] - only allow entity type tasks to have parent and subtask properties

- Backend rejects setting Parent Task/Subtasks properties on non-task entities (400 error)
- New for_entity_type filter on list properties API hides inapplicable properties
- Frontend passes entity type when fetching properties for "Add Properties" modal

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
