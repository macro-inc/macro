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
source: enriched
---

# fix slow consumer

[#5301](https://github.com/macro-inc/macro/pull/5301), merged 2026-07-30.

## Symptom

The Soup realtime consumer was slow while processing updates.

## Root cause

`SoupRealtimeServiceImpl` awaited recipient lookup and publication on the consumer path.

## Fix

`soup_realtime/src/domain/service.rs` queues patches for a background worker. The synchronous notification method drops work when the bounded buffer is full.

## How it was found

_not recorded_

## Prevention

`crates/soup_realtime/src/domain/service/test.rs` updates the service tests for background publication and checks the zero-recipient and separate recipient-entity cases.

## Prior art

None found.
