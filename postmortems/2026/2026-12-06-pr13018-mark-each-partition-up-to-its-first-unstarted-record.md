---
pr: 13018
title: "fix(search-processing): mark each partition up to its first unstarted record"
date: 2026-12-06
area: "search-processing"
crates:
  - "kafka_util"
  - "macro_event_broker_inbound"
  - "search_processing_service"
paths:
  - "crates/platform/events/kafka_util/AGENTS.md"
  - "crates/platform/events/kafka_util/README.md"
  - "crates/platform/events/kafka_util/src/lib.rs"
  - "crates/platform/events/kafka_util/src/test.rs"
  - "crates/platform/events/macro_event_broker/inbound/src/kafka_event_consumer.rs"
  - "docs/runbooks/search-freshness.md"
  - "infra/stacks/monitoring/monitors/search-freshness.ts"
  - "postmortems/2026/2026-12-06-pr13018-mark-each-partition-up-to-its-first-unstarted-record.md"
  - "services/search_processing_service/AGENTS.md"
  - "services/search_processing_service/README.md"
  - "services/search_processing_service/src/inbound/kafka_consumer.rs"
  - "services/search_processing_service/src/inbound/kafka_consumer/email.rs"
  - "services/search_processing_service/src/inbound/kafka_consumer/metrics.rs"
  - "services/search_processing_service/src/inbound/kafka_consumer/metrics/test.rs"
  - "services/search_processing_service/src/inbound/kafka_consumer/offsets.rs"
  - "services/search_processing_service/src/inbound/kafka_consumer/offsets/test.rs"
  - "services/search_processing_service/src/inbound/kafka_consumer/test.rs"
severity: user-facing
source: written
---

# fix(search-processing): mark each partition up to its first unstarted record

[#13018](https://github.com/macro-inc/macro/pull/13018), merged 2026-12-06.

## Symptom

The search processing consumer committed every record asynchronously at
handoff to its workers, queueing one commit request per record behind a
backlog, and a crash lost the records still queued in the worker
channels. A graceful stop had to rewind each partition with a synchronous
commit that could itself fail (`not_rewound`, `rewind_unconfirmed`).

## Root cause

Workers finish out of order, so the consumer committed at handoff rather
than after the work, and relied on the stop's rewind to redeliver queued
records; a crash skipped the rewind.

## Fix

The offset ledger yields one mark per partition, its first record no
worker started, never lower than its last mark, and the poll loop marks
it with `kafka_util`'s new `mark_position`. Revocation and close commit
the marks, so a stop, rebalance or crash redelivers queued records. A
lost partition's mark and newest record are forgotten, and its open
records finish without marking it.

## How it was found

Code reading while moving the sequential consumers to marks (#13017).

## Prevention

`offsets.rs` and the consumer tests cover the marks taken, records cut
off at a stop, and a partition lost and reassigned mid-batch.

## Prior art

- #12706 fix(email-focus): stop the focus worker running out of memory
  behind a backlog: the same per-record asynchronous commit, fixed there
  for one worker.
- #11274 fix(search): redeliver the events a stopping consumer had queued
  but not started: the offset ledger and stop rewind this stack builds on.
- #13851 fix: never commit a message whose teammates were not looked up:
  commit only after the work.
