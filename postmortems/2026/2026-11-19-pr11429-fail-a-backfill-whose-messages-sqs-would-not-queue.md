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
source: backfilled
---

# fix(search): fail a backfill whose messages SQS would not queue

[#11429](https://github.com/macro-inc/macro/pull/11429), merged 2026-11-19.

## Symptom

_not recorded_

## Root cause

`SendMessageBatch` can answer 200 and still refuse some of a batch's entries. The search event queue's bulk send ignored those, so a backfill job read `completed` while some of its calls, chats, threads or documents were never queued and never indexed.

## Fix

- `sqs_client::search`: each batch resends the entries SQS refused for a reason on its side, twice at most (100 ms, then 200 ms). Entries SQS blames on the request are not resent. The entries it still refuses come back to the caller as `UnqueuedEntry` (id, code, sender fault). The send's span records `resent` and `unqueued`, and one warning lists the refused codes and up to 10 refused ids, so an operator can rerun just those.
- `SearchEventPublisher::publish` returns how many messages the queue would not take. The offset and cursor drains add them to the job as `not_queued` and to the receipt.
- `BackfillJobs::finish`: a job with any `not_queued` ends `failed` with the count in `error`, also when it was cancelled. `GET /internal/backfill/{job_id}` reports `not_queued`, counted in messages: one email message carries several threads.
- README: what `completed` now promises and what to do on a `failed` job with `not_queued` (rerun the refused ids or the same scope; upserts are idempotent).

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
