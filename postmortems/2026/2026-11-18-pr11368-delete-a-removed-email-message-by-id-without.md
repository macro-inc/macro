---
pr: 11368
title: "fix(search): delete a removed email message by id without forcing a refresh"
date: 2026-11-18
area: "search"
crates:
  - "opensearch_client"
  - "search_processing_service"
paths:
  - "crates/opensearch_client/AGENTS.md"
  - "crates/opensearch_client/src/delete/email.rs"
  - "crates/opensearch_client/src/delete/email/test.rs"
  - "crates/opensearch_client/src/email.rs"
  - "crates/opensearch_client/src/error.rs"
  - "crates/opensearch_client/src/test_support.rs"
  - "crates/opensearch_client/src/upsert/email.rs"
  - "services/search_processing_service/src/inbound/kafka_consumer/email.rs"
  - "services/search_processing_service/src/inbound/kafka_consumer/test.rs"
  - "services/search_processing_service/src/process/email/remove.rs"
severity: user-facing
source: enriched
---

# fix(search): delete a removed email message by id without forcing a refresh

[#11368](https://github.com/macro-inc/macro/pull/11368), merged 2026-11-18.

## Symptom

Dense runs of email deletes could take seconds per message and back up the search-processing partition.

## Root cause

`delete_email_message` used delete-by-query with a forced refresh, flushing buffered writes across the email index for each matching deletion.

## Fix

`crates/opensearch_client/src/delete/email.rs` deletes the event thread's document by ID and sweeps copies under other threads without forcing a refresh. The alternate write path in `src/email.rs` refreshes where it needs a fresh reread.

## How it was found

_not recorded_

## Prevention

`delete/email/test.rs` checks request order, absence of forced refresh, and missing-document handling. The search-processing consumer tests cover the revised delete result.

## Prior art

- [#11281](https://github.com/macro-inc/macro/pull/11281): Added the cross-thread cleanup for a moved message's old copies.
