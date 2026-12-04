---
pr: 4615
title: "fix acl in properties"
date: 2026-07-09
area: "unknown"
crates: []
paths:
  - "js/app/packages/service-clients/service-properties/openapi.json"
  - "rust/cloud-storage/Cargo.lock"
  - "rust/cloud-storage/ai_tools/src/tool_context.rs"
  - "rust/cloud-storage/crm/Cargo.toml"
  - "rust/cloud-storage/crm/src/inbound/toolset/get_company.rs"
  - "rust/cloud-storage/crm/src/inbound/toolset/list_companies.rs"
  - "rust/cloud-storage/crm/src/inbound/toolset/mod.rs"
  - "rust/cloud-storage/document_storage_service/src/api/annotations/create_comment.rs"
  - "rust/cloud-storage/document_storage_service/src/api/context.rs"
  - "rust/cloud-storage/document_storage_service/src/api/graphql_soup.rs"
  - "rust/cloud-storage/entity_access/src/domain/models.rs"
  - "rust/cloud-storage/graphql_soup/Cargo.toml"
  - "rust/cloud-storage/graphql_soup/src/loaders.rs"
  - "rust/cloud-storage/properties/Cargo.toml"
  - "rust/cloud-storage/properties/src/domain/error.rs"
  - "rust/cloud-storage/properties/src/domain/model.rs"
  - "rust/cloud-storage/properties/src/domain/ports.rs"
  - "rust/cloud-storage/properties/src/domain/service.rs"
  - "rust/cloud-storage/properties/src/domain/service_impl/helpers.rs"
  - "rust/cloud-storage/properties/src/domain/service_impl/mod.rs"
  - "rust/cloud-storage/properties/src/domain/service_impl/task_properties.rs"
  - "rust/cloud-storage/properties/src/domain/test.rs"
  - "rust/cloud-storage/properties/src/inbound/axum_router.rs"
  - "rust/cloud-storage/properties/src/inbound/axum_router/definitions.rs"
  - "rust/cloud-storage/properties/src/inbound/axum_router/entities.rs"
  - "rust/cloud-storage/properties/src/inbound/axum_router/extract.rs"
  - "rust/cloud-storage/properties/src/inbound/axum_router/options.rs"
  - "rust/cloud-storage/properties/src/inbound/axum_router/tags.rs"
  - "rust/cloud-storage/properties/src/inbound/toolset/get_entity_properties.rs"
  - "rust/cloud-storage/properties/src/inbound/toolset/set_entity_property.rs"
  - "rust/cloud-storage/properties/src/lib.rs"
  - "rust/cloud-storage/properties/src/outbound/permission_service.rs"
severity: user-facing
source: backfilled
---

# fix acl in properties

[#4615](https://github.com/macro-inc/macro/pull/4615), merged 2026-07-09.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

This PR fixes a number of ACL issues with the current properties, namely that the acl checks were handled at the axum router layer rather than being a part of the service interface, which placed the responsibility on the caller to correctly perform their own access checks. 

This approach brings properties closer to the "good" approach where the EntityAccessReceipt newtypes can be used as a sentinel to represent valid access, without having to perform bespoke access check as part of the properties domain. This is a much cleaner separation of concerns and prevents callers from "holding it wrong"

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
