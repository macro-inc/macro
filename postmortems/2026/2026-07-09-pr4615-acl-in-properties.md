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
source: enriched
---

# fix acl in properties

[#4615](https://github.com/macro-inc/macro/pull/4615), merged 2026-07-09.

## Symptom

_not recorded_

## Root cause

Properties operations relied on caller-specific authorization checks at the Axum router layer, leaving domain callers responsible for enforcing access themselves.

## Fix

The properties service interface takes typed access receipts for protected operations. Callers such as the AI tool context and CRM company tools obtain and pass receipts before reading or mutating properties.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
