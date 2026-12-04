---
pr: 5301
title: "fix slow consumer"
date: 2026-07-30
area: "unknown"
crates:
  - "macro_event_broker"
  - "soup_realtime"
paths:
  - "crates/macro_event_broker/src/domain/models.rs"
  - "crates/macro_event_broker/src/outbound/kafka_event_consumer.rs"
  - "crates/soup_realtime/src/domain/ports.rs"
  - "crates/soup_realtime/src/domain/service.rs"
  - "crates/soup_realtime/src/domain/service/test.rs"
  - "crates/soup_realtime/src/inbound/kafka_consumer.rs"
  - "crates/soup_realtime/src/inbound/kafka_consumer/test.rs"
  - "crates/soup_realtime/src/outbound/entity_access.rs"
severity: user-facing
source: backfilled
---

# fix slow consumer

[#5301](https://github.com/macro-inc/macro/pull/5301), merged 2026-07-30.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Clean up soup realtime consumer and move the db query into background thread, dropping messages if the buffer is full

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
