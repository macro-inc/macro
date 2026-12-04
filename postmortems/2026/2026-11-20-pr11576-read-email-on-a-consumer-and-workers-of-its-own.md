---
pr: 11576
title: "fix(search): read email on a consumer and workers of its own"
date: 2026-11-20
area: "search"
crates:
  - "search_processing_service"
paths:
  - "docs/runbooks/search-freshness.md"
  - "infra/stacks/monitoring/monitors/search-freshness.ts"
  - "infra/stacks/monitoring/routing.test.ts"
  - "services/search_processing_service/AGENTS.md"
  - "services/search_processing_service/README.md"
  - "services/search_processing_service/src/inbound/kafka_consumer.rs"
  - "services/search_processing_service/src/inbound/kafka_consumer/backlog.rs"
  - "services/search_processing_service/src/inbound/kafka_consumer/test.rs"
  - "services/search_processing_service/src/main.rs"
severity: user-facing
source: backfilled
---

# fix(search): read email on a consumer and workers of its own

[#11576](https://github.com/macro-inc/macro/pull/11576), merged 2026-11-20.

## Symptom

_not recorded_

## Root cause

The indexer read all ten topics through one member of its consumer group, into one pool of ten workers, and the poll loop waits on a full worker channel. During an email backlog every worker channel holds email, so a document, channel message, calendar event or agent session record waits behind that email work even with the prefetch bounded (#11382): seconds per record at production's pace, and they add up to the non-email lag seen during the backlog.

Measured on a private Kafka 3.9.1 broker with a harness that mirrors one task: the poll loop (ten workers, 16-slot channels, blocking handoff, commit after handoff), the shipped prefetch bound, one deep email partition processed at production's email service times, and nine live topics getting one record a second. Two 10-minute runs each:

| | live lag p50 | p90 | p99 | max | email records/s |
| --- | --- | --- | --- | --- | --- |
| one member for every topic (main) | 3.5 s, 3.6 s | 8.1 s, 8.2 s | 13.7 s, 14.9 s | 20.0 s, 16.6 s | 21.3, 20.8 |
| an email member and a live member, same group | 13 ms, 17 ms | 163 ms, 150 ms | 457 ms, 389 ms | 940 ms, 917 ms | 22.1, 21.7 |

## Fix

- Two lanes, declared next to `DeclaredMacroEvent`: `EmailLaneEvent` (`macro.email`) and `LiveLaneEvent` (every other topic). `run_event_consumer`, the poll loop, the commit and rewind helpers and the backlog sampler are generic over the lane; a lane's decoded event converts into `DeclaredMacroEvent`, so ordering keys, coalescing, processing and SQS replays are unchanged.
- `main.rs` supervises one consumer per lane, each with its own poll loop, ten workers, reread claims, offset ledger, graceful-stop rewind and restart. A lane that fails restarts alone while the other keeps reading.
- A stopping task leaves the group once (`LeaveTogether`): after its rewind each lane waits for the other lane's, or 6.5 s from the stop for a lane that is not running, before its member leaves. `kafka.consumer_stop` records the wait as `leave_wait_ms`.
- The silent-indexer heartbeat is split by lane (`search-indexer-silent` for the live topics, new `search-email-indexer-silent` for `macro.email`), since one lane's readings would hide the other lane going quiet.
- Logs from the supervisor and the consumer, and the `kafka.consumer_stop` span, carry `lane`.
- Tests: the lanes split the declared topics exactly, with email alone in its lane, and the backlog metrics classify topics into the same lanes; each lane decodes its records as the declared topics do and rejects the other lane's; a lane waits for the other lane's rewind before leaving, and no longer than the deadline.
- README: the delivery contract describes the lanes and what still shares a queue; the rollout step that said the group starts at `earliest` now says what the code does (`INITIAL_OFFSET = Latest`: a partition without a committed offset starts at its newest record). `AGENTS.md` and the search freshness runbook follow.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `infra/stacks/monitoring/routing.test.ts`

## Prior art

_not recorded_
