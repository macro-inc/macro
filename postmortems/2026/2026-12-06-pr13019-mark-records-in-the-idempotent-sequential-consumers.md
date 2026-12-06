---
pr: 13019
title: "fix(kafka): mark records in the idempotent sequential consumers"
date: 2026-12-06
area: "kafka"
crates:
  - "agent_harness_service"
  - "agent_trigger_service"
  - "kafka_util"
  - "macro_event_broker_inbound"
  - "scheduled_action_inbound"
  - "suggestions_inbound"
  - "task_date_firings_inbound"
  - "time_tracking_inbound"
paths:
  - "Cargo.lock"
  - "crates/ai/routines/scheduled_action/inbound/src/kafka_consumer.rs"
  - "crates/ai/routines/scheduled_action/inbound/src/kafka_consumer/test.rs"
  - "crates/ai/suggestions/suggestions/inbound/src/kafka_consumer.rs"
  - "crates/ai/suggestions/suggestions/inbound/src/kafka_consumer/test.rs"
  - "crates/ai/suggestions/suggestions/inbound/src/run_consumer.rs"
  - "crates/ai/suggestions/suggestions/inbound/src/run_consumer/test.rs"
  - "crates/platform/events/kafka_util/AGENTS.md"
  - "crates/platform/events/kafka_util/README.md"
  - "crates/platform/events/kafka_util/src/lib.rs"
  - "crates/platform/events/kafka_util/src/progress/test.rs"
  - "crates/platform/events/kafka_util/src/statistics.rs"
  - "crates/platform/events/kafka_util/src/statistics/test.rs"
  - "crates/platform/events/kafka_util/src/test.rs"
  - "crates/platform/events/macro_event_broker/inbound/src/kafka_event_consumer.rs"
  - "crates/projects/tasks/task_date_firings/inbound/Cargo.toml"
  - "crates/projects/tasks/task_date_firings/inbound/src/kafka_consumer.rs"
  - "crates/projects/time_tracking/inbound/Cargo.toml"
  - "crates/projects/time_tracking/inbound/src/task_close_consumer.rs"
  - "docs/guides/add-kafka-event.md"
  - "postmortems/2026/2026-12-06-pr13019-mark-records-in-the-idempotent-sequential-consumers.md"
  - "services/agent_harness_service/src/lib.rs"
  - "services/agent_harness_service/src/trigger.rs"
  - "services/agent_trigger_service/src/main.rs"
  - "services/search_processing_service/README.md"
severity: user-facing
source: written
---

# fix(kafka): mark records in the idempotent sequential consumers

[#13019](https://github.com/macro-inc/macro/pull/13019), merged 2026-12-06.

## Symptom

The routine event intake, suggestion resolution and runs, task date
timer and planned session release consumers committed every record
synchronously, a broker round trip per record. After the earlier marks
changes, a member of a group starting at the latest offset killed before
the timer's first commit resumed at the newest record, skipping what it
had not reached.

## Root cause

Per-record synchronous commits were kept although replaying these
consumers is harmless. Marks left a partition with no committed offset
until the first timed commit, a window per-record commits did not have.

## Fix

The five consumers mark each record handled. `commit_handled` remains
for consumers whose replay starts work they can't deduplicate (agent
commands and triggers). Each partition's first mark since it was
assigned is committed at once, asynchronously (`commit_first_mark`), so
the window is a broker round trip again.

## How it was found

Code reading while moving the other consumers to marks (#13017, #13018).

## Prevention

`kafka_util`'s tests cover the first-mark commit and the revoked
partitions; the consumers' test fakes record marks. The guides say only
consumers whose replay can't be deduplicated commit each record.

## Prior art

- #12706 fix(email-focus): stop the focus worker running out of memory
  behind a backlog: the same per-record asynchronous commit, fixed there
  for one worker.
- #11274 fix(search): redeliver the events a stopping consumer had queued
  but not started: the offset ledger and stop rewind this stack builds on.
- #13851 fix: never commit a message whose teammates were not looked up:
  commit only after the work.
