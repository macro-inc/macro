---
pr: 11182
title: "fix(email-e2e): wait until the broker serves the event topics"
date: 2026-11-18
area: "email-e2e"
crates:
  - "email_e2e"
paths:
  - ".github/workflows/email_e2e.yml"
  - ".github/workflows/email_e2e_browser.yml"
  - "crates/email_e2e/AGENTS.md"
  - "crates/email_e2e/src/infra/kafka.rs"
  - "crates/email_e2e/src/stack.rs"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/email_e2e.rs"
severity: user-facing
source: backfilled
---

# fix(email-e2e): wait until the broker serves the event topics

[#11182](https://github.com/macro-inc/macro/pull/11182), merged 2026-11-18.

## Symptom

_not recorded_

## Root cause

Scenarios that start `document_storage_service` failed both tries in the first seconds of an `Email end-to-end` job: the service exited at startup with `UnknownTopicOrPartition` on `macro.notifications`, when it assigns itself the topic's partitions. The harness had created the topics just before starting it, but a fresh broker does not serve a topic as soon as the controller accepts it: the broker applies the controller's records in order, and the first consumer group makes it create the 50 partitions of `__consumer_offsets`. On a loaded runner each partition log took 0.2 to 1.6 s, about 15 to 18 s in all, and until then the broker answered that every topic created after did not exist. The browser suite's stacks start the same way.

## Fix

- `ensure_topics()` creates the missing event topics and then waits, through `wait::eventually`, until the broker's metadata lists every declared topic with no error and a leader for each partition. A failed read counts as not ready yet; on a timeout the report says what the broker last answered.
- Every stack calls it once, before it starts any service, instead of only before document storage and the Focus worker, on the broker the services are given (`KAFKA_BROKERS` from the scenario's environment, else `EMAIL_E2E_KAFKA_BROKERS`). The stack server's stacks for the browser suite go through the same start.
- The Kafka service container of the email end-to-end workflows sets `KAFKA_OFFSETS_TOPIC_NUM_PARTITIONS` to 1, so `__consumer_offsets` is one partition and the broker's stall at the start of a job is short.
- The crate guide says when the topics are created and why the harness waits.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `.github/workflows/email_e2e.yml`
- `tooling/xtask/crates/xtask_workflows/src/workflows/email_e2e.rs`

## Prior art

_not recorded_
