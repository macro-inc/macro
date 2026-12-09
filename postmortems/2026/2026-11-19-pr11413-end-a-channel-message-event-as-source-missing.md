---
pr: 11413
title: "fix(search): end a channel message event as source_missing when its channel is gone"
date: 2026-11-19
area: "search"
crates:
  - "comms_db_client"
  - "search_processing_service"
paths:
  - "crates/comms_db_client/src/channels/channel_exists.rs"
  - "crates/comms_db_client/src/channels/mod.rs"
  - "services/search_processing_service/README.md"
  - "services/search_processing_service/src/inbound/kafka_consumer.rs"
  - "services/search_processing_service/src/inbound/kafka_consumer/attempts.rs"
  - "services/search_processing_service/src/inbound/kafka_consumer/attempts/test.rs"
  - "services/search_processing_service/src/inbound/kafka_consumer/message.rs"
  - "services/search_processing_service/src/inbound/kafka_consumer/test.rs"
  - "services/search_processing_service/src/process/channel.rs"
  - "services/search_processing_service/src/process/channel/test.rs"
severity: user-facing
source: enriched
---

# fix(search): end a channel message event as source_missing when its channel is gone

[#11413](https://github.com/macro-inc/macro/pull/11413), merged 2026-11-19.

## Symptom

Indexing a posted message for a channel deleted before processing repeatedly failed.

## Root cause

The Kafka handler treated the missing channel and message as a retriable indexing failure.

## Fix

In `kafka_consumer/message.rs`, the handler checks that the channel still exists and returns `SourceMissing` when it is gone. The attempt wrapper accepts that terminal outcome.

## How it was found

_not recorded_

## Prevention

`kafka_consumer/attempts/test.rs` checks completion on the first attempt for a missing source.

## Prior art

- [#11389](https://github.com/macro-inc/macro/pull/11389): Added the retry and replay policy used by the indexer.
