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
source: backfilled
---

# fix(search): redeliver the events a stopping consumer had queued but not started

[#11274](https://github.com/macro-inc/macro/pull/11274), merged 2026-11-18.

## Symptom

_not recorded_

## Root cause

search-processing-service commits each Kafka record's offset as soon as the record is handed to an in-memory worker channel. When ECS stops a task (an autoscaling scale-in or a deploy), the consumer stops polling and drains those channels, but ECS kills the container 10 s after the stop signal. Events still queued or processing at that moment are gone, because their offsets are already committed. One slow event is enough to hold a worker past 10 s, and the queued events behind it are then lost.

Measured on a local stack: one inbox disconnect (a slow, blocking 500,000-document delete) is published, then 300 thread reindex events, and the service is stopped 3 s later with a 10 s stop timeout and started again.

| | main | this branch |
| --- | --- | --- |
| thread events indexed after the restart | 284 of 300 | 300 of 300 |
| what the stop did | killed after the timeout; 16 committed events, one worker's queue, never processed | drained 5.0 s, then committed 2 partitions back, and the 18 unfinished records were redelivered |

That run used an earlier revision that also rewound to the record a worker was processing (here the blocking delete). The final revision leaves that record out, as described below. It is the same rewind, tested in unit tests rather than re-measured.

## Fix

- While running, nothing changes: offsets are still committed at handoff.
- The consumer also keeps a ledger of the records it has taken but not finished (`inbound/kafka_consumer/offsets.rs`). A record enters it when received; its worker reports when it starts the record and when it finishes it, whatever the outcome. Coalesced and malformed records finish at once. A partition leaves the ledger once it has no open records.
- On shutdown it stops polling. A handoff waiting on a full channel is abandoned: that record was never committed. The workers get 5 s, half of the 10 ECS allows, to finish what they hold, and any still running are aborted.
- After a graceful stop, each partition still in the consumer's assignment is committed synchronously back to its first record no worker started. The partition's next owner redelivers it and everything after it on that partition, including records that did finish, which processing handles because upserts and deletes are idempotent. Partitions the consumer no longer owns are left to their owner.
- A record a worker had started and did not finish is never the point a partition is committed back to, so a record that hangs or kills its worker is not retried on every stop. It is replayed only when a record queued before it on the same partition is, since a committed offset cannot skip it. An offset with a started delivery is never a target even when a rebalance queued a second delivery of it.
- Workers still running at the deadline are aborted and get half a second to stop, so their last start and finish reports reach the ledger before it is read.
- Nothing is committed back when a worker panicked during the run. An error exit, such as a worker that died, waits for the workers with no deadline, as before, and only logs what it left.
- A `kafka.consumer_stop` span records the drain time, aborted workers, whether a worker panicked, and the counts of lost, rewound, not-rewound and unconfirmed records. The logs list them as `topic/partition@offset`. A rewind whose assignment read or commit failed is reported as unconfirmed, with a note to check the group's committed offsets before a backfill.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
