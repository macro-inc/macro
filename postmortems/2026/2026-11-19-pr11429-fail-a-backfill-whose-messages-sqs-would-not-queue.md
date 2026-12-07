---
pr: 11429
title: "fix(search): fail a backfill whose messages SQS would not queue"
date: 2026-11-19
area: "search"
crates:
  - "search_processing_service"
  - "sqs_client"
paths:
  - "crates/sqs_client/Cargo.toml"
  - "crates/sqs_client/src/search.rs"
  - "crates/sqs_client/src/search/test.rs"
  - "services/search_processing_service/README.md"
  - "services/search_processing_service/src/api/internal/backfill.rs"
  - "services/search_processing_service/src/domain/agent_session_index.rs"
  - "services/search_processing_service/src/domain/email_attachment_status.rs"
  - "services/search_processing_service/src/domain/email_attachment_status/test.rs"
  - "services/search_processing_service/src/domain/jobs.rs"
  - "services/search_processing_service/src/domain/jobs/test.rs"
  - "services/search_processing_service/src/domain/models.rs"
  - "services/search_processing_service/src/domain/ports.rs"
  - "services/search_processing_service/src/domain/service.rs"
  - "services/search_processing_service/src/domain/service/test.rs"
  - "services/search_processing_service/src/outbound/publisher.rs"
  - "services/search_processing_service/src/outbound/source/test.rs"
severity: user-facing
source: enriched
---

# fix(search): fail a backfill whose messages SQS would not queue

[#11429](https://github.com/macro-inc/macro/pull/11429), merged 2026-11-19.

## Symptom

A search backfill could report completed while some entities never reached the indexing queue.

## Root cause

The bulk SQS send treated a successful HTTP response as success for every entry and ignored individual failures.

## Fix

`sqs_client/src/search.rs` retries eligible refused entries and returns the remaining failures. Backfill drains expose `not_queued`, and jobs with unqueued entries finish failed.

## How it was found

_not recorded_

## Prevention

`sqs_client/src/search/test.rs` and `search_processing_service/src/domain/jobs/test.rs` and `service/test.rs` cover partial failure and job reporting.

## Prior art

- [#11389](https://github.com/macro-inc/macro/pull/11389): Addressed partial failure later in the search indexing pipeline.
