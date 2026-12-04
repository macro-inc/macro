---
pr: 6339
title: "fix(documents): record a created document's mentions so References finds it"
date: 2026-09-14
area: "documents"
crates:
  - "channels"
  - "comms_db_client"
  - "document_storage_service"
  - "documents"
paths:
  - ".github/workspace-dep-closures.json"
  - ".sqlx/query-235e8cd97b37c00ee58d9eb468ec4fba328d2e134496915eeb6e2fc1f420eec3.json"
  - ".sqlx/query-8e79c2b1ccfeacc66703adc9e342120cb8bf19ff928b35f90735924e2e2d801f.json"
  - "Cargo.lock"
  - "crates/channels/src/outbound/pg_channels_repo.rs"
  - "crates/channels/src/outbound/pg_channels_repo/tests.rs"
  - "crates/comms_db_client/src/entity_mentions/create_entity_mentions.rs"
  - "crates/comms_db_client/src/entity_mentions/create_entity_mentions/test.rs"
  - "crates/comms_db_client/src/entity_mentions/mod.rs"
  - "crates/documents/Cargo.toml"
  - "crates/documents/src/domain/create.rs"
  - "crates/documents/src/domain/create/test.rs"
  - "crates/documents/src/domain/ports.rs"
  - "crates/documents/src/domain/ports/mentions.rs"
  - "crates/documents/src/inbound/axum_router.rs"
  - "crates/documents/src/inbound/axum_router/tests.rs"
  - "crates/documents/src/inbound/toolset.rs"
  - "crates/documents/src/outbound.rs"
  - "crates/documents/src/outbound/mention_tracker.rs"
  - "services/document_storage_service/src/main.rs"
severity: user-facing
source: enriched
---

# fix(documents): record a created document's mentions so References finds it

[#6339](https://github.com/macro-inc/macro/pull/6339), merged 2026-09-14.

## Symptom

An email mentioned in a newly created task appeared in the task body but the email's References card omitted that task.

## Root cause

New document content bypassed the interactive editor mention tracker, and the task composer did not yet have a block ID for mention tracking.

## Fix

`DocumentCreator::create_markdown_text` extracts and records mentions after the document is finalized, using the Lexical service to classify targets. `create_entity_mentions.rs` writes reference rows, and `pg_channels_repo.rs` returns one row per source entity when a document mentions a target more than once.

## How it was found

_not recorded_

## Prevention

`crates/documents/src/domain/create/test.rs` covers tracking during document creation. `crates/comms_db_client/src/entity_mentions/create_entity_mentions/test.rs` checks source document linkage, and `crates/channels/src/outbound/pg_channels_repo/tests.rs` covers reference lookup.

## Prior art

None found.
