---
pr: 6690
title: "fix(activity): batch sync editors and debounce in DSS"
date: 2026-09-24
area: "activity"
crates:
  - "activity"
  - "document_storage_service"
  - "documents"
  - "sdk"
  - "search_processing_service"
  - "soup_realtime"
  - "sync-service"
  - "web"
  - "webhook"
paths:
  - "Cargo.lock"
  - "apps/web/src/lib/service-clients/service-storage/generated/schemas/documentSyncContentUpdatedMetadata.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/schemas/documentSyncContentUpdatedMetadataActor.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/schemas/documentSyncEditor.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/schemas/documentSyncEditorOnBehalfOf.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/schemas/index.ts"
  - "apps/web/src/lib/service-clients/service-storage/openapi.json"
  - "crates/activity/src/inbound/kafka_consumer.rs"
  - "crates/documents/Cargo.toml"
  - "crates/documents/src/domain/activity.rs"
  - "crates/documents/src/domain/activity/test.rs"
  - "crates/documents/src/domain/events.rs"
  - "crates/documents/src/domain/events/test.rs"
  - "crates/documents/src/domain/ports.rs"
  - "crates/documents/src/domain/service/content_events.rs"
  - "crates/documents/src/domain/service/tests/sync_content.rs"
  - "crates/documents/src/inbound/axum_router/sync_content_updated.rs"
  - "crates/documents/src/inbound/axum_router/tests.rs"
  - "crates/documents/src/inbound/axum_router/tests/sync_content.rs"
  - "crates/documents/src/outbound.rs"
  - "crates/documents/src/outbound/editing_activity.rs"
  - "crates/documents/src/outbound/editing_activity/test.rs"
  - "crates/soup_realtime/src/inbound/kafka_consumer/test.rs"
  - "crates/webhook/src/domain/ingestion/test.rs"
  - "docs/AGENT_GUIDE/documents.md"
  - "docs/AGENT_GUIDE/surfaces.md"
  - "packages/sdk/generated/storage/index.ts"
  - "packages/sdk/generated/storage/types.gen.ts"
  - "packages/sdk/specs/storage.json"
  - "services/document_storage_service/src/main.rs"
  - "services/document_storage_service/src/service/activity.rs"
  - "services/search_processing_service/src/api/internal/extract_sync/test.rs"
  - "services/search_processing_service/src/inbound/kafka_consumer/test.rs"
  - "services/sync-service/README.md"
  - "services/sync-service/src/domain/document.rs"
  - "services/sync-service/src/domain/document/test.rs"
  - "services/sync-service/src/dss_internal.rs"
  - "services/sync-service/src/durable_object.rs"
  - "services/sync-service/src/durable_object/document_api.rs"
  - "services/sync-service/src/durable_object/document_effects.rs"
  - "services/sync-service/src/state.rs"
  - "services/sync-service/src/storage.rs"
  - "services/sync-service/src/storage/backends/durable_kv.rs"
  - "services/sync-service/src/websocket.rs"
  - "services/sync-service/tests/activity.test.ts"
  - "services/sync-service/tests/awareness.test.ts"
  - "services/sync-service/tests/document_sync.test.ts"
  - "services/sync-service/tests/utils.ts"
severity: user-facing
source: backfilled
---

# fix(activity): batch sync editors and debounce in DSS

[#6690](https://github.com/macro-inc/macro/pull/6690), merged 2026-09-24.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Human document body edits were missing from Activity. Sync now collects the actual authenticated editors and sends their identities with its existing snapshot/search notification. DSS records one Edited activity when an editor starts editing, then suppresses further events until that editor has been inactive for five minutes.

The Durable Object only deduplicates and drains an in-memory editor list: no Activity storage, per-edit background tasks, extra timers, or additional normal-path network calls. Human HTTP edits do not add oplog attribution writes. Agent attribution is preserved; anonymous edits, duplicate updates, viewers, and idle peers add no editors.

One content event still triggers one search extraction. DSS's separate Activity consumer owns the shared Redis inactivity window, with atomic expiry refresh, a bounded timeout, and best-effort failure handling. Search and document persistence never wait for Activity. An uncertain Redis timeout may lose the Activity row for that continuous editing session; this is an intentional best-effort limit. Old payloads remain supported, and an older DSS rejecting the new field gets one retry without Activity hints.

Validation:
- 251 documents, 50 Activity, and 28 Sync Rust tests passed; strict Clippy, rustfmt, Biome, ast-grep, and explicit oxlint checks passed. `just check` passed before schema generation; its all-generated TypeScript inputs were linted explicitly with the same rules because the wrapper treats ignored files as an error.
- 91 compiled-Worker tests cover editor batches, duplicate/read-only filtering, stalled and failing DSS, and legacy request fallback.
- All five local review categories passed. Redis tests cover concurrent starts, sliding expiry, independent identities, and replay decisions.
- 84,000 local benchmark ACKs, zero failures; no observed latency regression, including a sustained run through periodic snapshot saves. Local Miniflare measurement, not a production latency guarantee.
- Uncut Chrome proof: first edit 52 → 53 actions; continued editing and five real idle minutes remain 53; resumed editing 53 → 54. Videos and benchmark artifacts stay outside the PR.

Reconciled with main. No database migrations or generated proof artifacts are included.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `crates/documents/src/domain/service/tests/sync_content.rs`
- `crates/documents/src/inbound/axum_router/tests.rs`
- `crates/documents/src/inbound/axum_router/tests/sync_content.rs`
- `services/sync-service/tests/activity.test.ts`
- `services/sync-service/tests/awareness.test.ts`
- `services/sync-service/tests/document_sync.test.ts`
- `services/sync-service/tests/utils.ts`

## Prior art

_not recorded_
