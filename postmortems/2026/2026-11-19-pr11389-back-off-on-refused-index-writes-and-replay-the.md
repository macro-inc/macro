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
source: backfilled
---

# fix(search): back off on refused index writes and replay the ones that still fail

[#11389](https://github.com/macro-inc/macro/pull/11389), merged 2026-11-19.

## Symptom

_not recorded_

## Root cause

Two ways an indexing failure disappeared:

- OpenSearch answers a `_bulk` request with HTTP 200 while refusing or rejecting items in it. The email, call and document bulk paths logged the failed items (or, for a single call segment, ignored them) and the event counted as indexed.
- A 429 was an ordinary failure: three attempts within about three seconds, then the event was logged and dropped. Its offset was already committed, so nothing replayed it.

Reproduced on a private OpenSearch node with a one-slot write queue: 24 concurrent email bulks of 300 messages all came back HTTP 200, with 7,003 of 7,200 items refused (`429 rejected_execution_exception`). Through the client on main, all 24 calls returned `Ok` (23 with every item refused, one with 103 of 300 refused). On this branch all 24 return `BulkItemsFailed` with a `TooManyRequests` refusal. A mapping error in one item behaves the same way (a 400 item inside a 200 answer).

Production logs over the 14 days to 18 Nov, read-only: no 429, rejected-execution or circuit-breaker errors on the retry, drop or SQS paths, and no item-level failure logged by the email or call bulk paths, even while OpenSearch was saturated; saturation showed as latency. What did drop was 1,433 events after three attempts:

| Events dropped | Cause |
| --- | --- |
| 550 `message.posted` | the channel message row was not found |
| 381 `document.content_uploaded` | invalid UTF-8 in HTML (stopped on 10 Nov) |
| about 270, mostly document syncs and email deletes | delete-by-query version conflicts that cannot clear within three seconds while the index refresh interval is longer than that |
| the rest | other errors |

So the fix keeps the two defects above from hiding a failure, and gives every event whose attempts fail a second chance a minute later instead of a log line.

## Fix

```
Kafka record ──> worker ──> Attempts::run ──ok──> indexed / ignored
                               │ 3 attempts (1 s, 2 s); while OpenSearch
                               │ refuses writes: 8 attempts, doubling waits
                               │ up to 30 s, half random; a stop ends the wait
                               ▼ failed
               ReplayBrokerEvent (original record, broker time, traceparent)
               on the search event queue, invisible for 60 s ─────> retry_queued
                               │       (queueing failed ──────────> dropped)
                               ▼
               SQS worker: same handler, one attempt per delivery
                 ok ─────────────────────────────────────────────> indexed
                 row still missing ──────────────────────────────> source_missing
                 failed, first delivery ──> redelivered ─────────> failed
                 failed, second delivery ──> dead-letter queue ──> dropped
```

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
