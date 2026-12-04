---
pr: 8458
title: "fix(call): refresh Soup when a Granola meeting is imported"
date: 2026-10-21
area: "call"
crates:
  - "call"
  - "document_cognition_service"
  - "search_processing_service"
  - "soup_realtime"
paths:
  - "Cargo.lock"
  - "crates/call/src/domain/activity.rs"
  - "crates/call/src/domain/events.rs"
  - "crates/call/src/domain/events/test.rs"
  - "crates/call/src/domain/imports.rs"
  - "crates/call/src/domain/imports/test.rs"
  - "crates/call/src/domain/service.rs"
  - "crates/call/src/outbound/pg_imported_call_repo/test.rs"
  - "crates/soup_realtime/AGENTS.md"
  - "crates/soup_realtime/Cargo.toml"
  - "crates/soup_realtime/README.md"
  - "crates/soup_realtime/src/inbound/kafka_consumer.rs"
  - "crates/soup_realtime/src/inbound/kafka_consumer/test.rs"
  - "docs/agent-guide/calls.md"
  - "services/document_cognition_service/src/server.rs"
  - "services/search_processing_service/src/inbound/kafka_consumer/call.rs"
severity: user-facing
source: backfilled
---

# fix(call): refresh Soup when a Granola meeting is imported

[#8458](https://github.com/macro-inc/macro/pull/8458), merged 2026-10-21.

## Symptom

_not recorded_

## Root cause

Calls imported from Granola (#7722) showed up in the soup list only after a
reload. The import published no event, and `soup_realtime` never read
`macro.calls`, so the soup list had nothing to react to.

## Fix

Imports now go through the same path as other soup sources:

```
granola_sync tick ─► CallImportService::ingest ─► upsert
                                     │
                                     └─► macro.calls: call.record_imported
                                                   │
                     soup_realtime (group soup-realtime)
                                                   │  Patch::Updated(Call)
                                                   ▼
                       access expansion ─► macro.soup ─► soupUpdates subscription
```

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
