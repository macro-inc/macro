---
pr: 14719
title: "fix(search-processing): spread live partitions across available tasks"
date: 2026-12-08
area: "search-processing"
crates:
  - "kafka_util"
  - "search_processing_service"
paths:
  - "crates/platform/events/kafka_util/AGENTS.md"
  - "crates/platform/events/kafka_util/src/lib.rs"
  - "crates/platform/events/kafka_util/src/test.rs"
  - "docs/runbooks/search-freshness.md"
  - "docs/runbooks/queues.md"
  - "services/search_processing_service/README.md"
  - "services/search_processing_service/src/inbound/kafka_consumer.rs"
severity: user-facing
source: written
---

# fix(search-processing): spread live partitions across available tasks

[#14719](https://github.com/macro-inc/macro/pull/14719), merged 2026-12-08.

## Symptom

Adding search-processing tasks beyond six did not add live Kafka processing capacity. Slow live handlers could hold unrelated entity changes behind them while other tasks owned no live partition.

## Root cause

Nine live topics each have six partitions. Librdkafka's default range assignor assigns each topic independently to the same first six eligible members. The two disjoint lane subscriptions still negotiate one strategy in their shared group.

## Fix

Opt this group into eager round-robin, distributing live partitions across all ten eligible members. The previous `range,roundrobin` preference shares round-robin with new members, so a single rolling deploy and rollback are compatible. Other groups keep their default. Per-topic capacity and ordinary rebalance pauses remain.

## How it was found

Processing logs showed six live owners while ten tasks ran. A local broker fixture reproduced this with ten live and ten email consumers. Pinned client source showed the per-topic range assignment and the compatible default strategy list.

## Prevention

The mock-broker regression delivers from all 54 live partitions and checks six active members before the opt-in and ten after it, while email stays isolated. An opt-in Kafka 3.9.1 regression verifies one new member interoperates with nineteen default members and all ten live members consume. The mock cannot negotiate different first strategies, so it cannot cover that migration itself. Startup logs identify the configured strategy; the runbook explains how to verify ownership without mistaking task turnover or a single topic for aggregate capacity.

## Prior art

- [#11434](https://github.com/macro-inc/macro/pull/11434): backlog scaling documented the six-member range-assignment limit; tasks without partitions omit scaling samples.
- [#11576](https://github.com/macro-inc/macro/pull/11576): email and live lanes share a group with disjoint subscriptions and coordinated shutdown.
- [#11382](https://github.com/macro-inc/macro/pull/11382): group-specific prefetch provides the scoped configuration precedent.
- [#14649](https://github.com/macro-inc/macro/pull/14649): statistics distinguish reassignment from real pending work; this change preserves that observer.
