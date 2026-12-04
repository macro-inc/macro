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
source: enriched
---

# fix(search): read email on a consumer and workers of its own

[#11576](https://github.com/macro-inc/macro/pull/11576), merged 2026-11-20.

## Symptom

During an email indexing backlog, unrelated search events could remain delayed even after fetch prefetch was bounded.

## Root cause

Email and live topics still shared a poll loop and worker pool. A full email worker channel blocked the consumer's handoff to other topics.

## Fix

The search processing service runs separate email and live consumers with independent worker pools, commits, and restart handling. Shutdown coordinates their group leave, and monitoring labels each lane separately.

## How it was found

A private broker harness measured live-event delay under a deep email backlog.

## Prevention

`services/search_processing_service/src/inbound/kafka_consumer/test.rs` verifies topic assignment, decoding, and metrics lanes.

## Prior art

- [#11382](https://github.com/macro-inc/macro/pull/11382): bounded the shared fetch queue before worker-pool isolation.
