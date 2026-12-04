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
source: backfilled
---

# fix(collab-surface): reserve document ids and require ready surfaces for tokens

[#7192](https://github.com/macro-inc/macro/pull/7192), merged 2026-10-04.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

- Ensuring a new collab surface id refuses (409) an id that already names a document (live or soft-deleted) or already has a sync-service session; both are checked before any row is written. An id held by a deleted surface is still reported as gone (410).
- Retrying a pending surface re-checks the document id and keeps treating an existing session as its own earlier initialization.
- The public ensure accepts only random (v4/v7) surface ids (400 otherwise).
- Token minting requires a ready surface (409 while pending) and refuses a surface whose id names a document. Parent comment access mints a read-only token.
- Creating a document with a caller-chosen id refuses (409) an id that already has a sync-service session (public/internal `POST /documents`, starter documents, email-attachment imports).
- The document-id lookup is a `DocumentIds` port in collab_surface, implemented at the composition roots over `macro_db_client`'s `does_document_exist`; collab_surface's dependency closure is unchanged.

## How it was found

_not recorded_

## Prevention

- `cargo test -p collab_surface --all-features` (28), `cargo test -p documents` lib (316), DSS tests (39 + 3 + 39), `macro_db_client` helper test.
- clippy `-D warnings` on collab_surface, documents and DSS; `cargo check` DSS + ai_tools; `just check`.
- OpenAPI and SDK specs regenerated for the new 409 responses.

## Prior art

_not recorded_
