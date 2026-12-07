---
pr: 11382
title: "fix(search): keep other topics from waiting behind an email backlog"
date: 2026-11-18
area: "search"
crates:
  - "kafka_util"
  - "search_processing_service"
paths:
  - "crates/kafka_util/AGENTS.md"
  - "crates/kafka_util/README.md"
  - "crates/kafka_util/src/lib.rs"
  - "crates/kafka_util/src/test.rs"
  - "services/search_processing_service/AGENTS.md"
  - "services/search_processing_service/README.md"
  - "services/search_processing_service/src/inbound/kafka_consumer.rs"
severity: user-facing
source: enriched
---

# fix(search): keep other topics from waiting behind an email backlog

[#11382](https://github.com/macro-inc/macro/pull/11382), merged 2026-11-18.

## Symptom

A large email indexing backlog delayed unrelated events by tens of minutes even on topics without their own backlog.

## Root cause

Search processing shared librdkafka's local fetch queue across topics, and the default queue let email records fill it.

## Fix

`kafka_util` adds per-group bounded prefetch. Search processing uses that option to limit how much backlog can queue ahead of other topics.

## How it was found

Production record-age metrics showed delays on non-email topics. A private broker harness reproduced the queue behavior.

## Prevention

`crates/kafka_util/src/test.rs` uses a mock broker to check delivery from a quiet partition during a backlog.

## Prior art

None found.
