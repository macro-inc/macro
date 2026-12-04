---
pr: 506
title: "fix [properties-be] - bunch of fixes"
date: 2025-12-09
area: "unknown"
crates: []
paths:
  - "rust/cloud-storage/Cargo.lock"
  - "rust/cloud-storage/models_properties/src/lib.rs"
  - "rust/cloud-storage/models_properties/src/shared/entity_reference.rs"
  - "rust/cloud-storage/models_properties/src/shared/mod.rs"
  - "rust/cloud-storage/properties_db_client/.sqlx/query-d7b0cf2d0add26c4c959e055b70f8ee8faf694757d7187135602b7508f0b0eca.json"
  - "rust/cloud-storage/properties_db_client/src/entity_properties/get.rs"
  - "rust/cloud-storage/properties_service/Cargo.toml"
  - "rust/cloud-storage/properties_service/src/api/permissions.rs"
  - "rust/cloud-storage/properties_service/src/api/properties/entities/delete_property.rs"
  - "rust/cloud-storage/properties_service/src/api/properties/entities/get.rs"
  - "rust/cloud-storage/properties_service/src/api/properties/metadata.rs"
  - "rust/cloud-storage/system_properties/src/domain/model/constants/system_property_key.rs"
severity: user-facing
source: backfilled
---

# fix [properties-be] - bunch of fixes

[#506](https://github.com/macro-inc/macro/pull/506), merged 2025-12-09.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

- Metadata properties now include specific_entity_type (Owner → User, Project → Project)
- Properties removable except required Task properties (10 built-in Task properties protected)
- Task entity type enabled for properties API with document-based permissions

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
