---
pr: 11389
title: "fix(search): back off on refused index writes and replay the ones that still fail"
date: 2026-11-19
area: "search"
crates:
  - "opensearch_client"
  - "search_processing_service"
  - "sqs_client"
  - "sqs_worker"
paths:
  - "Cargo.lock"
  - "crates/opensearch_client/AGENTS.md"
  - "crates/opensearch_client/src/error.rs"
  - "crates/opensearch_client/src/upsert.rs"
  - "crates/opensearch_client/src/upsert/document.rs"
  - "crates/opensearch_client/src/upsert/document/test.rs"
  - "crates/opensearch_client/src/upsert/email.rs"
  - "crates/opensearch_client/src/upsert/test.rs"
  - "crates/sqs_client/src/search.rs"
  - "crates/sqs_client/src/search/replay.rs"
  - "crates/sqs_client/src/search/replay/test.rs"
  - "crates/sqs_worker/src/lib.rs"
  - "crates/sqs_worker/src/receive_messages.rs"
  - "docs/runbooks/search-freshness.md"
  - "infra/stacks/monitoring/monitors/search-freshness.ts"
  - "services/search_processing_service/AGENTS.md"
  - "services/search_processing_service/Cargo.toml"
  - "services/search_processing_service/README.md"
  - "services/search_processing_service/src/inbound/kafka_consumer.rs"
  - "services/search_processing_service/src/inbound/kafka_consumer/agent_session.rs"
  - "services/search_processing_service/src/inbound/kafka_consumer/attempts.rs"
  - "services/search_processing_service/src/inbound/kafka_consumer/attempts/test.rs"
  - "services/search_processing_service/src/inbound/kafka_consumer/calendar_event.rs"
  - "services/search_processing_service/src/inbound/kafka_consumer/call.rs"
  - "services/search_processing_service/src/inbound/kafka_consumer/channel.rs"
  - "services/search_processing_service/src/inbound/kafka_consumer/chat.rs"
  - "services/search_processing_service/src/inbound/kafka_consumer/context.rs"
  - "services/search_processing_service/src/inbound/kafka_consumer/document.rs"
  - "services/search_processing_service/src/inbound/kafka_consumer/email.rs"
  - "services/search_processing_service/src/inbound/kafka_consumer/message.rs"
  - "services/search_processing_service/src/inbound/kafka_consumer/metrics.rs"
  - "services/search_processing_service/src/inbound/kafka_consumer/project.rs"
  - "services/search_processing_service/src/inbound/kafka_consumer/property.rs"
  - "services/search_processing_service/src/inbound/kafka_consumer/replay.rs"
  - "services/search_processing_service/src/inbound/kafka_consumer/replay/test.rs"
  - "services/search_processing_service/src/inbound/kafka_consumer/test.rs"
  - "services/search_processing_service/src/main.rs"
  - "services/search_processing_service/src/process.rs"
  - "services/search_processing_service/src/process/call.rs"
  - "services/search_processing_service/src/process/context.rs"
  - "services/search_processing_service/src/process/document/raw_document.rs"
  - "services/search_processing_service/src/process/email/upsert.rs"
  - "services/search_processing_service/src/process/email/upsert/test.rs"
  - "services/search_processing_service/src/process/worker.rs"
severity: user-facing
source: enriched
---

# fix(search): back off on refused index writes and replay the ones that still fail

[#11389](https://github.com/macro-inc/macro/pull/11389), merged 2026-11-19.

## Symptom

Search updates could be marked successful even when OpenSearch rejected bulk items. Retried writes could also disappear after the last refusal.

## Root cause

Bulk handlers treated HTTP 200 as success despite failed items, and the event offset could already be committed when short retries ended.

## Fix

Classify item failures in `opensearch_client/src/upsert.rs`. Back off for refusals and replay events whose attempts still fail.

## How it was found

A private OpenSearch reproduction returned HTTP 200 with thousands of item-level 429s that the original client counted as successes.

## Prevention

`crates/opensearch_client/src/upsert/test.rs` and `upsert/document/test.rs` cover classification and upsert handling.

## Prior art

- [#9719](https://github.com/macro-inc/macro/pull/9719): It added retries for another OpenSearch failure mode.
