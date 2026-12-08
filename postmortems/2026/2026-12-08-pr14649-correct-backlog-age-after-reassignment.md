---
pr: 14649
title: "fix(search-processing): correct backlog age after reassignment"
date: 2026-12-08
area: "search-processing"
crates:
  - "kafka_util"
  - "search_processing_service"
paths:
  - "crates/platform/events/kafka_util/AGENTS.md"
  - "crates/platform/events/kafka_util/src/lib.rs"
  - "crates/platform/events/kafka_util/src/test.rs"
  - "services/search_processing_service/AGENTS.md"
  - "services/search_processing_service/README.md"
  - "services/search_processing_service/src/inbound/kafka_consumer.rs"
  - "services/search_processing_service/src/inbound/kafka_consumer/backlog.rs"
  - "services/search_processing_service/src/inbound/kafka_consumer/backlog/test.rs"
  - "docs/runbooks/search-freshness.md"
severity: user-facing
source: written
---

# fix(search-processing): correct backlog age after reassignment

[#14649](https://github.com/macro-inc/macro/pull/14649), merged 2026-12-08.

## Symptom

A quiet partition's pending-age gauge rose every minute for hours even though its events had already been processed, driving misleading freshness and scaling signals.

## Root cause

The sampler treated a rising cached high watermark with an unset application position as newly pending records. librdkafka preserves cached watermarks across assignment changes, while the application position stays unset until a record is delivered. A reassignment at the committed end could therefore age an already-consumed watermark until the next event arrived.

## Fix

Use fresh, reduced fetch statistics to distinguish caught-up assignments from prefetched records. Expire stale observations and reset history across rebalances, preserving unfinished worker records and real queued-work ages. Diagnostic spans expose the age source and partition state without event payloads.

## How it was found

Read-only metrics and spans isolated linear ramps on quiet partitions during scaling. A synthetic librdkafka mock-broker reproduction and the original sampler reported 8,360 seconds with zero unfinished records. Separate real queueing delays were left outside this gauge fix.

## Prevention

Regression tests cover a caught-up reassignment, queued records before first delivery, stale or previous-assignment statistics, and old workers still processing after reassignment. The first statistics count establishes a baseline without erasing existing history or making new work inherit an old completed record's timestamp. A mock-broker test uses statistics generated strictly after reassignment to verify that an unset application position can coexist with caught-up fetch progress.

## Prior art

- [#11391](https://github.com/macro-inc/macro/pull/11391): introduced watermark-based ages that remain visible while polling stalls.
- [#11274](https://github.com/macro-inc/macro/pull/11274): preserve duplicate-delivery accounting and queued-versus-started records for graceful-stop replay.
- [#11576](https://github.com/macro-inc/macro/pull/11576): separate lane workers still share consumer-group rebalances.
- [#11189](https://github.com/macro-inc/macro/pull/11189) and [#11382](https://github.com/macro-inc/macro/pull/11382): hot ordering keys and prefetched queues can cause real delays and must remain observable.
