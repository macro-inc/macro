---
pr: 14708
title: "fix(search-processing): skip disabled calendar events before queueing"
date: 2026-12-08
area: "search-processing"
crates:
  - "search_processing_service"
paths:
  - "services/search_processing_service/src/inbound/kafka_consumer.rs"
  - "services/search_processing_service/src/inbound/kafka_consumer/test.rs"
  - "services/search_processing_service/AGENTS.md"
  - "services/search_processing_service/README.md"
  - "docs/runbooks/search-freshness.md"
severity: user-facing
source: written
---

# fix(search-processing): skip disabled calendar events before queueing

[#14708](https://github.com/macro-inc/macro/pull/14708), merged 2026-12-08.

## Symptom

Calendar events waited in shared live worker queues even while calendar search was disabled. A full worker queue stopped the lane from admitting unrelated changes.

## Root cause

The calendar setting was checked only inside processing, after bounded handoff. Records that would immediately be ignored still occupied worker capacity and could block the shared poll loop.

## Fix

Apply the existing setting before handoff, retain ignored outcomes and zero attempts, and close skipped ledger entries before the normal offset commit. Keep the processing guard for SQS replays. Enabled calendar events keep their ordered worker path. Long document cleanup and other queue contention remain outside this change.

## How it was found

Read-only traces paired long admission waits with near-zero ignored calendar handlers. A bounded-channel regression reproduces disabled calendar admission waiting behind an unrelated queued record.

## Prevention

Regressions cover disabled creates, updates and deletes against a full queue, immediate ledger cleanup and ignored metrics, enabled calendar backpressure, and both settings with a closed worker channel. The trace regression checks the Kafka parent, delivery coordinates, ignored outcome and zero attempts.

## Prior art

- [#11218](https://github.com/macro-inc/macro/pull/11218): skip no-op events before queue access and reread claims.
- [#11189](https://github.com/macro-inc/macro/pull/11189): a full sequential worker channel can block every topic in its lane.
- [#11476](https://github.com/macro-inc/macro/pull/11476): keep ignored outcomes separate from indexed writes.
- [#11274](https://github.com/macro-inc/macro/pull/11274): skipped deliveries must close their ledger entries to avoid shutdown rewind.
- [#11576](https://github.com/macro-inc/macro/pull/11576): separate email workers do not prevent contention among the other live topics.
