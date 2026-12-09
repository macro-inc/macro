---
pr: 9014
title: "fix(sync-service): name every document history author"
date: 2026-10-28
area: "sync-service"
crates:
  - "sync-service"
  - "web"
paths:
  - "apps/web/src/features/block-md/history/HistoryContext.tsx"
  - "apps/web/src/features/block-md/history/utils.ts"
  - "services/sync-service/AGENTS.md"
  - "services/sync-service/src/cf_worker.rs"
  - "services/sync-service/src/constants.rs"
  - "services/sync-service/src/d1.rs"
  - "services/sync-service/src/domain/document.rs"
  - "services/sync-service/src/domain/document/test.rs"
  - "services/sync-service/src/durable_object.rs"
  - "services/sync-service/src/durable_object/document_api.rs"
  - "services/sync-service/src/durable_object/peer_ids.rs"
  - "services/sync-service/src/socket/protocol.rs"
  - "services/sync-service/tests/peer_authors.test.ts"
severity: user-facing
source: enriched
---

# fix(sync-service): name every document history author

[#9014](https://github.com/macro-inc/macro/pull/9014), merged 2026-10-28.

## Symptom

Document history could show “Unknown” for edits with an identifiable author.

## Root cause

The sync service wrote `peer_user_map` only during explicit peer registration. Initialization, copy, HTTP updates, and WebSocket edits from unregistered peers left mappings missing.

## Fix

Record the peers that wrote operations on write paths and associate them with the caller or system author as appropriate. Copy source peer mappings when copying documents and display the system author in the history UI.

## How it was found

_not recorded_

## Prevention

`services/sync-service/src/domain/document/test.rs` adds `writing_peers_are_the_peers_with_operations_in_the_blob`.

## Prior art

None found.
