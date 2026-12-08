---
pr: 11569
title: "fix(search): spread one mailbox's thread reindex requests across the indexer workers"
date: 2026-11-20
area: "search"
crates:
  - "search_processing_service"
paths:
  - "services/search_processing_service/AGENTS.md"
  - "services/search_processing_service/README.md"
  - "services/search_processing_service/src/inbound/kafka_consumer.rs"
  - "services/search_processing_service/src/inbound/kafka_consumer/email.rs"
  - "services/search_processing_service/src/inbound/kafka_consumer/test.rs"
severity: user-facing
source: enriched
---

# fix(search): spread one mailbox's thread reindex requests across the indexer workers

[#11569](https://github.com/macro-inc/macro/pull/11569), merged 2026-11-20.

## Symptom

A mailbox import could slow an entire email search indexing partition and delay unrelated mailboxes.

## Root cause

`email_ordering_key` routed thread reindex requests by mailbox, and a full worker queue blocked the poll loop.

## Fix

Route reindex requests by their first thread ID. Coalesce consecutive queued single-thread rereads, while keeping other thread events in order.

## How it was found

Production sampling showed one partition barely catching up and a large share of reindex events from two mailboxes.

## Prevention

Added sharding, ordering, and coalescing cases in `search_processing_service/src/inbound/kafka_consumer/test.rs`.

## Prior art

None found.
