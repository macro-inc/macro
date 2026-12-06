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
source: enriched
---

# fix [properties] - only allow entity type tasks to have parent and subtask properties

[#616](https://github.com/macro-inc/macro/pull/616), merged 2025-12-16.

## Symptom

The Add Properties modal offered Parent Task and Subtasks for non-task items, and the properties API accepted those assignments.

## Root cause

The property definition list lacked an entity-type filter, and the entity property setter did not reject task-only definitions on other types.

## Fix

`SelectPropertyModal` passes the entity type through `usePropertySelection` to the new `for_entity_type` query parameter. The properties service applies the filter in `definitions/list.rs` and returns 400 for invalid assignments in `entities/set.rs`.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
