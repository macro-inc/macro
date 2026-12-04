---
pr: 11281
title: "fix(search): remove a moved email message's copies under its old threads"
date: 2026-11-18
area: "search"
crates:
  - "opensearch_client"
  - "search_processing_service"
paths:
  - "crates/opensearch_client/src/delete/email.rs"
  - "crates/opensearch_client/src/delete/email/test.rs"
  - "crates/opensearch_client/src/email.rs"
  - "crates/opensearch_client/src/error.rs"
  - "services/search_processing_service/AGENTS.md"
  - "services/search_processing_service/src/inbound/kafka_consumer/email.rs"
  - "services/search_processing_service/src/inbound/kafka_consumer/test.rs"
  - "services/search_processing_service/src/process/email/upsert.rs"
  - "services/search_processing_service/src/process/email/upsert/test.rs"
severity: user-facing
source: enriched
---

# fix(search): remove a moved email message's copies under its old threads

[#11281](https://github.com/macro-inc/macro/pull/11281), merged 2026-11-18.

## Symptom

Email search could return the same message under its current and former thread.

## Root cause

Search document IDs combined thread and message IDs. Indexing the same message after a
thread move wrote a new document without removing the former one.

## Fix

`services/search_processing_service/src/inbound/kafka_consumer/email.rs` uses a
sent-message upsert for app-originated sends. It writes the current document and calls
the OpenSearch deletion in `crates/opensearch_client/src/delete/email.rs` to remove
documents for that message under other threads.

## How it was found

_not recorded_

## Prevention

`services/search_processing_service/src/inbound/kafka_consumer/test.rs` and
`src/process/email/upsert/test.rs` cover event handling and sent-message upserts.
`crates/opensearch_client/src/delete/email/test.rs` updates delete coverage.

## Prior art

None found.
