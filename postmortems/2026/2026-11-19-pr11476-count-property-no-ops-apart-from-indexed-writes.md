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
source: backfilled
---

# fix(search): count property no-ops apart from indexed writes

[#11476](https://github.com/macro-inc/macro/pull/11476), merged 2026-11-19.

## Symptom

_not recorded_

## Root cause

Freshness reads `search.index.lag_ms{outcome:indexed}`, and every successful property handler counted as `indexed`, including writes that changed nothing in the index:

- A property change on an entity type without a search index (company, contact, initiative and the other unindexed types) logged a warning and returned Ok.
- A property write for an entity the index does not hold yet: the single-document `_update` writers turned OpenSearch's 404 `document_missing_exception` into Ok, and the email-thread update-by-query matched no message and returned Ok.

In production, from 01:00 to 16:00 UTC on 19 Nov, 4,467 property events were counted `indexed`. At least 320 of them (7.2%) were property changes on unindexed types: 224 company and 96 initiative, counted from that warning's indexed logs in the same window. Writes for entities missing from the index log only at debug, so production cannot count them today.

## Fix

- `opensearch_client`: the six entity-property writers return a `PropertyUpdate`:
  - `Applied`: the entity's documents now carry the properties.
  - `NotIndexed`: the index holds no document for the entity, so nothing changed; its next full index carries the properties.
  - The single-document writers report `NotIndexed` on a 404 `document_missing_exception`. Any other 404, such as a missing index, still fails.
  - The email-thread writer reports `NotIndexed` when its update-by-query matched no message (`total` is 0).
- `search_processing_service`:
  - The property handler maps `Applied` to `indexed`, `NotIndexed` to `no_index_change`, and an unindexed entity type to `ignored`.
  - `no_index_change` is the outcome the handoff already gives an event that cannot change the index, so dashboards and monitors need no change: they read `outcome:indexed`, and the outcome panel already graphs `no_index_change` and `ignored`.
- README: what `ignored` and `no_index_change` mean for property events.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
