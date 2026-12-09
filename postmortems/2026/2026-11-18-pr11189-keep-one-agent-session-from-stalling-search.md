---
pr: 11189
title: "fix(search): keep one agent session from stalling search indexing"
date: 2026-11-18
area: "search"
crates:
  - "search_processing_service"
paths:
  - "services/search_processing_service/AGENTS.md"
  - "services/search_processing_service/README.md"
  - "services/search_processing_service/src/inbound/kafka_consumer.rs"
  - "services/search_processing_service/src/inbound/kafka_consumer/agent_session.rs"
  - "services/search_processing_service/src/inbound/kafka_consumer/test.rs"
severity: user-facing
source: enriched
---

# fix(search): keep one agent session from stalling search indexing

[#11189](https://github.com/macro-inc/macro/pull/11189), merged 2026-11-18.

## Symptom

The search Kafka consumer fell days behind on email events while processing a burst from one agent session.

## Root cause

The poll loop waited whenever one worker's bounded channel filled. Each lifecycle event for the same session triggered an expensive full search reconcile on that worker.

## Fix

Coalesce queued lifecycle events whose handlers reread the session's full current state. Use `coalescible_reread_key` in the Kafka consumer to avoid redundant index writes and release unrelated traffic.

## How it was found

Consumer lag and event volume isolated one busy session, and a mixed local traffic run reproduced the email backlog.

## Prevention

Add coalescing and dispatch coverage in `search_processing_service/src/inbound/kafka_consumer/test.rs`.

## Prior art

- [#6376](https://github.com/macro-inc/macro/pull/6376): Added the agent session indexing path whose repeated reconciles filled the worker queue.
