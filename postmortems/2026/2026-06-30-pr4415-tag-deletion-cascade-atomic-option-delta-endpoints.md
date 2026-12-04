---
pr: 4415
title: "fix(properties): tag deletion cascade + atomic option delta endpoints"
date: 2026-06-30
area: "properties"
crates: []
paths:
  - "js/app/packages/property/src/tags/useDocTags.ts"
  - "js/app/packages/queries/properties/entity.ts"
  - "js/app/packages/service-clients/service-properties/client.ts"
  - "js/app/packages/service-clients/service-properties/generated/zod.ts"
  - "js/app/packages/service-clients/service-properties/openapi.json"
  - "rust/cloud-storage/.sqlx/query-17abbeaf7ccbb5164cf1d29f7c553e34a9164ae5129763481771597a731cc25f.json"
  - "rust/cloud-storage/.sqlx/query-517d22edfe5421d848804d496cf8a1ac59b76474ad1c8a695f41f324833bdcd6.json"
  - "rust/cloud-storage/.sqlx/query-9d1892f8bb8ba65131fa035ffe3e79f932f8668dd7dce998e2a885bcaf0d8bbf.json"
  - "rust/cloud-storage/.sqlx/query-c132d149b4610459f6c2ff333a128c8aa28e0bd9409ec0e9232f0edd27531887.json"
  - "rust/cloud-storage/properties/Cargo.toml"
  - "rust/cloud-storage/properties/src/domain/ports.rs"
  - "rust/cloud-storage/properties/src/domain/service.rs"
  - "rust/cloud-storage/properties/src/domain/service_impl/mod.rs"
  - "rust/cloud-storage/properties/src/domain/test.rs"
  - "rust/cloud-storage/properties/src/outbound/entity_property_queries.rs"
  - "rust/cloud-storage/properties/src/outbound/properties_pg_repo.rs"
  - "rust/cloud-storage/properties/src/outbound/test.rs"
  - "rust/cloud-storage/properties_db_client/src/property_options/delete.rs"
  - "rust/cloud-storage/properties_service/src/api/properties/entities/mod.rs"
  - "rust/cloud-storage/properties_service/src/api/properties/entities/option.rs"
  - "rust/cloud-storage/properties_service/src/api/properties/mod.rs"
  - "rust/cloud-storage/properties_service/src/api/properties/options/delete.rs"
  - "rust/cloud-storage/properties_service/src/api/swagger.rs"
severity: user-facing
source: backfilled
---

# fix(properties): tag deletion cascade + atomic option delta endpoints

[#4415](https://github.com/macro-inc/macro/pull/4415), merged 2026-06-30.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Deleting a tag/option now strips its id from every entity value that referenced it (in the same transaction as the delete), fixing the 400 on the next set-value PUT that echoed the dead id. Also adds atomic add/remove-option endpoints for multi-select values so concurrent tag edits to the same doc merge instead of clobbering each other, and switches the tag picker to use them.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
