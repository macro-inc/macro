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
source: enriched
---

# fix [properties-be] - bunch of fixes

[#506](https://github.com/macro-inc/macro/pull/506), merged 2025-12-09.

## Symptom

The properties API rejected tasks as unsupported and prevented removal of optional system properties. Owner and Project metadata lacked specific entity types.

## Root cause

`get_access_level` rejected tasks in `permissions.rs`. The lookup in `entity_properties/get.rs` filtered out all system properties before the deletion handler could check which were required.

## Fix

Use document access and metadata handling for tasks. The new `lookup_entity_property` returns a definition ID so `delete_entity_property` can reject only required task properties. Owner and Project metadata specify User and Project respectively.

## How it was found

_not recorded_

## Prevention

Updated `test_lookup_entity_property` in `properties_db_client/src/entity_properties/get.rs` to exercise the new lookup result.

## Prior art

None found.
