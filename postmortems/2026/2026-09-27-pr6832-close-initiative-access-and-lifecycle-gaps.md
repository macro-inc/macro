---
pr: 6832
title: "fix: close initiative access and lifecycle gaps"
date: 2026-09-27
area: "repo"
crates:
  - "document_storage_service"
  - "documents"
  - "harnesses"
  - "initiative"
  - "initiative_documents"
  - "models_permissions"
  - "sdk"
  - "src"
  - "web"
paths:
  - ".github/workspace-dep-closures.json"
  - ".sqlx/query-bd9bd32d3afaa137889ae90b81a8aa73266047c37c341ed60f965a4c58119b7a.json"
  - ".sqlx/query-c14338c83613a887a46aec25ace964ad0fcb992f5461c9e5be988c60b07862d3.json"
  - ".sqlx/query-c90a782357d39d9eca4093d6f719a31fa32916d97538ce3efec86327d9bd20e3.json"
  - "Cargo.lock"
  - "Cargo.toml"
  - "apps/web/src/lib/service-clients/service-storage/generated/schemas/createInitiativeRequest.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/schemas/createInitiativeRequestShareWithTeam.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/schemas/updateInitiativeRequest.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/schemas/updateInitiativeRequestMemberIds.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/zod.ts"
  - "apps/web/src/lib/service-clients/service-storage/openapi.json"
  - "crates/documents/Cargo.toml"
  - "crates/documents/src/domain.rs"
  - "crates/documents/src/domain/purge.rs"
  - "crates/documents/src/domain/purge/test.rs"
  - "crates/documents/src/outbound.rs"
  - "crates/documents/src/outbound/document_purge.rs"
  - "crates/documents/src/outbound/document_purge/test.rs"
  - "crates/harnesses/src/outbound/pg_harness_repo/tests.rs"
  - "crates/initiative/src/domain/models.rs"
  - "crates/initiative/src/domain/models/test.rs"
  - "crates/initiative/src/domain/ports.rs"
  - "crates/initiative/src/domain/service.rs"
  - "crates/initiative/src/domain/service/test.rs"
  - "crates/initiative/src/domain/service/test/access.rs"
  - "crates/initiative/src/inbound/axum_router.rs"
  - "crates/initiative/src/inbound/axum_router/assign_tasks.rs"
  - "crates/initiative/src/inbound/axum_router/test.rs"
  - "crates/initiative/src/inbound/axum_router/test/access.rs"
  - "crates/initiative/src/inbound/axum_router/unassign_task.rs"
  - "crates/initiative/src/outbound/pg_initiative_repo.rs"
  - "crates/initiative/src/outbound/pg_initiative_repo/tasks.rs"
  - "crates/initiative/src/outbound/pg_initiative_repo/test.rs"
  - "crates/initiative/src/outbound/pg_initiative_repo/test/access.rs"
  - "crates/initiative_documents/Cargo.toml"
  - "crates/initiative_documents/src/lib.rs"
  - "crates/models_permissions/src/share_permission/team_share.rs"
  - "crates/models_permissions/src/share_permission/team_share/test.rs"
  - "packages/sdk/generated/storage/types.gen.ts"
  - "packages/sdk/specs/storage.json"
  - "services/document_storage_service/Cargo.toml"
  - "services/document_storage_service/src/api/context.rs"
  - "services/document_storage_service/src/main.rs"
  - "services/document_storage_service/src/outbound/mod.rs"
severity: user-facing
source: enriched
---

# fix: close initiative access and lifecycle gaps

[#6832](https://github.com/macro-inc/macro/pull/6832), merged 2026-09-27.

## Symptom

_not recorded_

## Root cause

Initiative operations applied inconsistent authorization for task assignment and removal and did not share the same description cleanup path as documents.

## Fix

Compute effective caller permissions and default new initiatives to sharing with the creator's team. Unify the task membership authorization paths and route description cleanup through the document purge service while preserving associated tasks.

## How it was found

_not recorded_

## Prevention

Update access tests under `crates/initiative/src/domain/service/test/access.rs`, `inbound/axum_router/test/access.rs`, and `outbound/pg_initiative_repo/test/access.rs`, plus document purge tests.

## Prior art

None found.
