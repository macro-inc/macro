---
pr: 11274
title: "fix(search): redeliver the events a stopping consumer had queued but not started"
date: 2026-11-18
area: "search"
crates:
  - "kafka_util"
  - "macro_event_broker"
  - "search_processing_service"
paths:
  - "crates/kafka_util/src/lib.rs"
  - "crates/macro_event_broker/src/outbound/kafka_event_consumer.rs"
  - "services/search_processing_service/AGENTS.md"
  - "services/search_processing_service/README.md"
  - "services/search_processing_service/src/inbound/kafka_consumer.rs"
  - "services/search_processing_service/src/inbound/kafka_consumer/offsets.rs"
  - "services/search_processing_service/src/inbound/kafka_consumer/offsets/test.rs"
  - "services/search_processing_service/src/inbound/kafka_consumer/test.rs"
severity: user-facing
source: enriched
---

# fix(search): redeliver the events a stopping consumer had queued but not started

[#11274](https://github.com/macro-inc/macro/pull/11274), merged 2026-11-18.

## Symptom

A search consumer stopped during deployment or scale-in could lose Kafka records queued behind a slow worker.

## Root cause

The consumer committed offsets at handoff to in-memory channels, while shutdown could end before workers started those records.

## Fix

Track queued and started offsets with `OffsetLedger` and limit the graceful worker drain. Commit the earliest never-started offset back for each still-owned partition so queued records can be redelivered.

## How it was found

The PR body records a local stop-and-restart experiment with one slow inbox delete and 300 reindex events.

## Prevention

No new regression test added.

## Prior art

None found.
