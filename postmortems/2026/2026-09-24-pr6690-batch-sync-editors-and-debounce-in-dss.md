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
source: enriched
---

# fix(activity): batch sync editors and debounce in DSS

[#6690](https://github.com/macro-inc/macro/pull/6690), merged 2026-09-24.

## Symptom

Human edits to document bodies were missing from Activity.

## Root cause

The document sync event carried an actor for agent-attributed sessions, while human-only collaborative sessions had no editor attribution.

## Fix

The sync durable object collects authenticated editors and includes them in its snapshot notification. Document storage emits activity for the start of editing and suppresses repeats until five minutes of inactivity for that editor.

## How it was found

_not recorded_

## Prevention

`crates/documents/src/domain/activity/test.rs` covers human edit attribution, `crates/documents/src/outbound/editing_activity/test.rs` covers debouncing, and `services/sync-service/tests/activity.test.ts` covers sync activity behavior.

## Prior art

None found.
