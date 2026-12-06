---
pr: 11476
title: "fix(search): count property no-ops apart from indexed writes"
date: 2026-11-19
area: "search"
crates:
  - "opensearch_client"
  - "search_processing_service"
paths:
  - "crates/opensearch_client/src/calendar_event.rs"
  - "crates/opensearch_client/src/call_record.rs"
  - "crates/opensearch_client/src/chat.rs"
  - "crates/opensearch_client/src/document.rs"
  - "crates/opensearch_client/src/email.rs"
  - "crates/opensearch_client/src/project.rs"
  - "crates/opensearch_client/src/upsert/calendar_event.rs"
  - "crates/opensearch_client/src/upsert/call_record.rs"
  - "crates/opensearch_client/src/upsert/chat_message.rs"
  - "crates/opensearch_client/src/upsert/document.rs"
  - "crates/opensearch_client/src/upsert/email.rs"
  - "crates/opensearch_client/src/upsert/project.rs"
  - "crates/opensearch_client/src/upsert/properties.rs"
  - "crates/opensearch_client/src/upsert/properties/test.rs"
  - "services/search_processing_service/README.md"
  - "services/search_processing_service/src/inbound/kafka_consumer.rs"
  - "services/search_processing_service/src/inbound/kafka_consumer/attempts.rs"
  - "services/search_processing_service/src/inbound/kafka_consumer/property.rs"
  - "services/search_processing_service/src/inbound/kafka_consumer/test.rs"
  - "services/search_processing_service/src/outbound/property_search_indexer.rs"
  - "services/search_processing_service/src/process/properties.rs"
  - "services/search_processing_service/src/process/properties/test.rs"
severity: user-facing
source: enriched
---

# fix(search): count property no-ops apart from indexed writes

[#11476](https://github.com/macro-inc/macro/pull/11476), merged 2026-11-19.

## Symptom

Search freshness metrics counted property events as indexed even when nothing was written.

## Root cause

Property handlers returned generic success for unsupported entity types, missing indexed documents, and email-thread updates that matched no rows.

## Fix

Return explicit `PropertyUpdate` outcomes from the OpenSearch adapters and carry them through the property consumer. Count no-ops separately from applied writes in the lag telemetry.

## How it was found

_not recorded_

## Prevention

`opensearch_client/src/upsert/properties/test.rs`, `search_processing_service/src/process/properties/test.rs`, and `inbound/kafka_consumer/test.rs` cover outcome classification and reporting.

## Prior art

None found.
