---
pr: 6874
title: "fix(soup-realtime): backpressure fanout and commit only after delivery"
date: 2026-09-23
area: "soup-realtime"
crates:
  - "soup_realtime"
paths:
  - "crates/soup_realtime/src/domain/ports.rs"
  - "crates/soup_realtime/src/domain/service.rs"
  - "crates/soup_realtime/src/domain/service/test.rs"
  - "crates/soup_realtime/src/inbound/kafka_consumer.rs"
  - "crates/soup_realtime/src/inbound/kafka_consumer/test.rs"
severity: user-facing
source: enriched
---

# fix(soup-realtime): backpressure fanout and commit only after delivery

[#6874](https://github.com/macro-inc/macro/pull/6874), merged 2026-09-23.

## Symptom

Soup realtime changes could be acknowledged before publication to all recipients completed.

## Root cause

`notify_users` returned synchronously after queueing fanout work, giving the Kafka consumer no delivery result to await.

## Fix

`crates/soup_realtime/src/domain/service.rs` makes publication await queue capacity and completion. The Kafka consumer commits only after successful delivery so failed fanout can be retried.

## How it was found

_not recorded_

## Prevention

`crates/soup_realtime/src/domain/service/test.rs` and `crates/soup_realtime/src/inbound/kafka_consumer/test.rs` add coverage for fanout completion and committing after delivery.

## Prior art

- [#5301](https://github.com/macro-inc/macro/pull/5301): Addressed slow consumption in the same realtime fanout pipeline.
