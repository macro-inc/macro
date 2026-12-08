---
pr: 14886
title: "fix(event-stream): stop fetching unused Kafka topics and move event streams out of DSS"
date: 2026-12-08
area: "event-stream"
crates:
  - "event_stream"
  - "kafka_util"
  - "macro_event_broker"
  - "webhook"
paths:
  - "crates/integrations/webhook/core/src/ingestion.rs"
  - "crates/integrations/webhook/core/src/ingestion/test.rs"
  - "crates/integrations/webhook/inbound/src/kafka_consumer.rs"
  - "crates/integrations/webhook/inbound/src/kafka_consumer/test.rs"
  - "crates/platform/events/event_stream/core/src/catalog.rs"
  - "crates/platform/events/event_stream/core/src/catalog/test.rs"
  - "crates/platform/events/event_stream/core/src/switches.rs"
  - "crates/platform/events/event_stream/core/src/switches/test.rs"
  - "crates/platform/events/event_stream/core/src/topics.rs"
  - "crates/platform/events/event_stream/inbound/src/stream_consumer.rs"
  - "crates/platform/events/event_stream/inbound/src/stream_consumer/test.rs"
  - "crates/platform/events/kafka_util/src/lib.rs"
  - "crates/platform/events/kafka_util/src/test.rs"
  - "crates/platform/events/macro_event_broker/inbound/src/kafka_event_consumer.rs"
severity: internal
source: written
---

# fix(event-stream): stop fetching unused Kafka topics and move event streams out of DSS

[#14886](https://github.com/macro-inc/macro/pull/14886).

## Symptom

Document-storage service CPU rose about 1.8x when the release with #10696 rolled out and stayed there; MSK packet rate rose 4-5x and broker CPU roughly doubled. HTTP latency did not change.

## Root cause

#10696 widened both of the service's Kafka consumers to every public topic. The ungrouped live stream consumer, one per task, assigned every partition of every topic and dropped the switched-off email family only after `recv`, so each task still fetched, decrypted and decompressed it. `kafka_util` left librdkafka's `fetch.min.bytes` at 1, so with about 200 partitions each trickle record returned its own fetch. The webhook ingestion consumer decoded every public event, mostly email, whether or not any webhook named it.

## Fix

The live stream consumer assigns only the topics its switches leave on and reassigns when one flips (a topic switched off forgets its position). Every consumer sets `fetch.min.bytes` 64 KiB and `fetch.wait.max.ms` 100. Webhook ingestion skips, before decoding, records of topics ingested only as public events when no webhook names any of their events, and commits skipped offsets in batches. The live stream endpoints and both consumers moved from the document-storage service into their own `event_stream_service` (two tasks), routed from the gateway's `/dss/events/*` paths, so their Kafka work no longer loads document storage.

## How it was found

Production ECS, MSK and APM metrics compared before and after the deploy: the extra CPU sat outside any HTTP or consumer span, in Kafka client work, and stepped with the task rollover. Code reading then found the three paths above.

## Prevention

Unit tests cover the switch-filtered topic set, forgetting a switched-off topic's position, the fetch settings on grouped and ungrouped consumers, topic-level webhook interest, and the pre-decode skip with batched commits. Filtering belongs before assignment, not after `recv`.

## Prior art

- [#11382](https://github.com/macro-inc/macro/pull/11382): one consumer's fetch queue is shared by every assigned topic, so a topic it doesn't want still costs it; bounded prefetch was added then.
- [#11576](https://github.com/macro-inc/macro/pull/11576): email moved to a consumer of its own so its volume stops taxing other topics; same lesson, restrict what a consumer fetches.
