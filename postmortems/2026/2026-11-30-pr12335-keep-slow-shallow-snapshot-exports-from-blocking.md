---
pr: 12335
title: "fix(sync-service): keep slow shallow snapshot exports from blocking documents"
date: 2026-11-30
area: "sync-service"
crates:
  - "ai-editing-worker"
  - "collaboration"
  - "sync-service"
  - "sync_service_client"
paths:
  - "crates/sync_service_client/src/document_state.rs"
  - "packages/collaboration/src/collab/test-utils/test-server.ts"
  - "services/ai-editing-worker/AGENTS.md"
  - "services/ai-editing-worker/src/sync-document.ts"
  - "services/sync-service/AGENTS.md"
  - "services/sync-service/README.md"
  - "services/sync-service/src/domain.rs"
  - "services/sync-service/src/domain/compact_snapshot.rs"
  - "services/sync-service/src/domain/compact_snapshot/test.rs"
  - "services/sync-service/src/domain/document.rs"
  - "services/sync-service/src/inbound/durable_object.rs"
  - "services/sync-service/src/inbound/durable_object/callbacks.rs"
  - "services/sync-service/src/inbound/durable_object/document_api.rs"
  - "services/sync-service/src/inbound/durable_object/document_effects.rs"
  - "services/sync-service/src/socket/protocol.rs"
  - "services/sync-service/src/state.rs"
  - "services/sync-service/src/state/test.rs"
  - "services/sync-service/tests/document_atomic.test.ts"
severity: user-facing
source: enriched
---

# fix(sync-service): keep slow shallow snapshot exports from blocking documents

[#12335](https://github.com/macro-inc/macro/pull/12335), merged 2026-11-30.

## Symptom

Documents with long collaboration histories could time out on shallow state reads and block other requests to the same document.

## Root cause

Loro's default shallow export walked a long operation history to find its snapshot root and occupied the document worker.

## Fix

Bound the root search in `services/sync-service/src/domain/compact_snapshot.rs` and choose a larger retained history or full snapshot when needed. Use the policy for compact exports.

## How it was found

_not recorded_

## Prevention

Cover the walk budget in `compact_snapshot/test.rs` and snapshot behavior in `state/test.rs` and `tests/document_atomic.test.ts`.

## Prior art

None found.
