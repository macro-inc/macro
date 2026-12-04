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
source: enriched
---

# fix(call): refresh Soup when a Granola meeting is imported

[#8458](https://github.com/macro-inc/macro/pull/8458), merged 2026-10-21.

## Symptom

Imported meeting calls appeared in Soup only after a reload.

## Root cause

The call import did not publish an event and the Soup realtime consumer did not subscribe to the call topic.

## Fix

Emit `call.record_imported` from call ingestion and consume it in Soup realtime to refresh the imported call. Keep the integration event out of user activity ingestion.

## How it was found

_not recorded_

## Prevention

Add event, import and dispatch coverage in `call/src/domain/events/test.rs`, `domain/imports/test.rs` and `soup_realtime/src/inbound/kafka_consumer/test.rs`.

## Prior art

- [#7722](https://github.com/macro-inc/macro/pull/7722): Added the meeting import that lacked realtime updates.
