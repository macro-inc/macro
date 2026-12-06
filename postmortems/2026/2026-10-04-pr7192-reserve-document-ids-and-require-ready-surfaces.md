---
pr: 7192
title: "fix(collab-surface): reserve document ids and require ready surfaces for tokens"
date: 2026-10-04
area: "collab-surface"
crates:
  - "collab_surface"
  - "document_storage_service"
  - "documents"
  - "macro_db_client"
  - "sdk"
  - "web"
paths:
  - ".github/workspace-dep-closures.json"
  - ".sqlx/query-5307e0b89349055b2045f1a14c302ce32b1ac6b2869e91a54bbb24dd656bd76d.json"
  - ".sqlx/query-647501db840c893cdf8959bc01e70520b364baa832ffa0573179af9cd9efda53.json"
  - ".sqlx/query-7b960e99de9758063ef0f189bec909f9703d817af2a7aed68e6a5fc1bc94159e.json"
  - "Cargo.lock"
  - "apps/web/src/lib/service-clients/service-storage/openapi.json"
  - "crates/collab_surface/Cargo.toml"
  - "crates/collab_surface/src/domain/models.rs"
  - "crates/collab_surface/src/domain/ports.rs"
  - "crates/collab_surface/src/domain/service.rs"
  - "crates/collab_surface/src/domain/service/test.rs"
  - "crates/collab_surface/src/domain/token.rs"
  - "crates/collab_surface/src/inbound/axum_router.rs"
  - "crates/collab_surface/src/outbound.rs"
  - "crates/collab_surface/src/outbound/document_ids.rs"
  - "crates/collab_surface/src/outbound/pg_collab_surface_repo.rs"
  - "crates/collab_surface/src/outbound/pg_collab_surface_repo/test.rs"
  - "crates/collab_surface/src/outbound/surface_init.rs"
  - "crates/documents/src/domain/service.rs"
  - "crates/documents/src/domain/service/tests.rs"
  - "crates/macro_db_client/src/dcs/does_document_exist.rs"
  - "crates/macro_db_client/src/dcs/does_document_exist/test.rs"
  - "packages/sdk/generated/storage/types.gen.ts"
  - "packages/sdk/specs/storage.json"
  - "services/document_storage_service/src/api/context.rs"
  - "services/document_storage_service/src/main.rs"
severity: user-facing
source: enriched
---

# fix(collab-surface): reserve document ids and require ready surfaces for tokens

[#7192](https://github.com/macro-inc/macro/pull/7192), merged 2026-10-04.

## Symptom

Collaborative surfaces and documents could conflict in the shared sync namespace, and a pending surface could receive a token.

## Root cause

Surface reservation did not consistently check document IDs or existing sync sessions, and issuance did not require the surface to finish initialization.

## Fix

Check for reserved IDs before creating a surface and deny token issuance until the surface is ready. Keep parent comment access read-only and guard caller-chosen document IDs against existing sync sessions.

## How it was found

_not recorded_

## Prevention

Add coverage in `crates/collab_surface/src/domain/service/test.rs`, its PostgreSQL repository tests, `crates/documents/src/domain/service/tests.rs` and `macro_db_client/src/dcs/does_document_exist/test.rs`.

## Prior art

None found.
