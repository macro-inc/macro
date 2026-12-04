---
pr: 12529
title: "fix(search): page thread reindexes by message key and resume retries"
date: 2026-12-01
area: "search"
crates:
  - "email_db_client"
  - "search_processing_service"
paths:
  - ".sqlx/query-28d615d0f340256a9934e79d97e5bec684145fde33b80483ffa3cbc1e599153d.json"
  - "crates/email_db_client/src/messages/get_parsed_search.rs"
  - "crates/email_db_client/src/messages/test.rs"
  - "services/search_processing_service/AGENTS.md"
  - "services/search_processing_service/README.md"
  - "services/search_processing_service/src/domain/email_index.rs"
  - "services/search_processing_service/src/domain/email_index/test.rs"
  - "services/search_processing_service/src/inbound/kafka_consumer/email.rs"
  - "services/search_processing_service/src/inbound/kafka_consumer/email/test.rs"
  - "services/search_processing_service/src/inbound/kafka_consumer/property.rs"
  - "services/search_processing_service/src/outbound/email_index_source.rs"
  - "services/search_processing_service/src/outbound/email_thread_leases/test.rs"
  - "services/search_processing_service/src/outbound/property_search_indexer.rs"
  - "services/search_processing_service/src/process/properties.rs"
  - "services/search_processing_service/src/process/properties/test.rs"
severity: user-facing
source: enriched
---

# fix(search): page thread reindexes by message key and resume retries

[#12529](https://github.com/macro-inc/macro/pull/12529), merged 2026-12-01.

## Symptom

Thread reindexes could silently skip messages after a concurrent move or deletion. Failed attempts could repeatedly reindex the same opening pages.

## Root cause

The email indexer used offset pagination without a total order and started each retry at the first page.

## Fix

Page with the date and message ID key in `get_parsed_search.rs`. Track the last successfully written page in `ThreadResume` across consumer retries while retaining the existing write fence.

## How it was found

Review of the write fence found the skip and retry cases.

## Prevention

`crates/email_db_client/src/messages/test.rs` and `services/search_processing_service/src/domain/email_index/test.rs` cover keyed pages and resumed writes.

## Prior art

- [#12088](https://github.com/macro-inc/macro/pull/12088): It added the indexing lease and version fence used by resumed retries.
