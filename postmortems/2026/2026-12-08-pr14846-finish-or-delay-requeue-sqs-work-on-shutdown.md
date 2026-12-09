---
pr: 14846
title: "fix(search): finish or delay-requeue SQS work on shutdown"
date: 2026-12-08
area: "search"
crates:
  - "search_processing_service"
paths:
  - "services/search_processing_service/README.md"
  - "services/search_processing_service/src/main.rs"
  - "services/search_processing_service/src/process/context.rs"
  - "services/search_processing_service/src/process/document/raw_document.rs"
  - "services/search_processing_service/src/process/worker.rs"
  - "services/search_processing_service/src/process/worker/test.rs"
severity: user-facing
source: written
---

# fix(search): finish or delay-requeue SQS work on shutdown

[#14846](https://github.com/macro-inc/macro/pull/14846), merged 2026-12-08.

## Symptom

When `search_processing_service` scaled in on ECS, updates arriving on `search-event-queue` (such as calendar event upserts or document updates) were dead-lettered within seconds instead of retried, leaving those records missing from OpenSearch with no indexing error logged.

## Root cause

`search-event-queue` redrives to its DLQ after `maxReceiveCount = 2` receives (120 s visibility timeout), and each ECS task runs multiple SQS workers (`WORKER_COUNT = 3`) holding concurrent `ReceiveMessage` long-polls. In `services/search_processing_service/src/process/worker.rs`, shutdown immediately called `ChangeMessageVisibility(0)` whenever a worker saw `stop.is_cancelled()` after `await_receive`, and again on any message still running after `DRAIN_GRACE` (5 s). Setting visibility to 0 allowed a sibling worker's still-open `ReceiveMessage` in the same stopping task (or another stopping task during a deploy) to pick up the message milliseconds later on receive #2 and immediately release it at visibility 0 again, causing the next poll to redrive it into the DLQ. Any message already on receive #2 that was interrupted at `DRAIN_GRACE` was likewise guaranteed to dead-letter.

## Fix

Pinned one shared `StopDeadline` across all SQS workers on `SIGTERM` (via a lightweight watcher task in `run_search_processing_workers`) and kept processing batches whose in-flight `ReceiveMessage` answered after `SIGTERM` until `DRAIN_GRACE` (5 s) elapses (`STOPPED_RECEIVE_GRACE = 3 s < DRAIN_GRACE`), so fast updates finish and delete cleanly without spending extra receives. Offloaded synchronous `parse_pdf_pages` extraction in `src/process/document/raw_document.rs` onto Tokio's blocking pool (`spawn_blocking`) behind a single-permit async `Semaphore` (`PDFIUM_GATE`) so PDF parsing or PDFium's internal lock cannot block the worker task from polling `DRAIN_GRACE` or pile up abandoned blocking parses behind the mutex, and bounded Tokio runtime teardown in `src/main.rs` (`runtime.shutdown_timeout(1 s)`) so an abandoned blocking parse cannot delay process exit past ECS `stopTimeout` after workers and telemetry finish draining. Replaced all `ChangeMessageVisibility(0)` shutdown hand-backs with `hand_back_on_stop`: any message still unfinished at `DRAIN_GRACE` (or arriving past it) is re-sent as a fresh copy with `DelaySeconds = 15` (strictly past ECS's 10 s `stopTimeout`) and an incremented `macro_shutdown_requeues` attribute (capped at SQS's 10-attribute limit), followed by a best-effort delete of the interrupted original delivery within one shared 3 s budget (2 s send timeout, remainder to delete; if the delete fails or times out, the replacement is still delivered while the original may later redeliver or dead-letter on its visibility timeout). Once a message reaches `MAX_SHUTDOWN_REQUEUES = 3` or if the replacement send fails, it is left untouched for its visibility timeout (never visibility 0) so hanging messages still follow normal redrive.

## How it was found

Production autoscaling scale-in events coincided with sudden DLQ increases within 30 s and missing calendar event documents in OpenSearch despite intact database rows, paired with SQS receive counts exceeding sends during the scale-in minute and task worker stop logs spaced tens of milliseconds apart.

## Prevention

Added unit tests in `services/search_processing_service/src/process/worker/test.rs` asserting that post-stop receives finish fast messages and delay-requeue slow ones on the shared drain deadline without ever calling `ChangeMessageVisibility(0)`, that concurrent batches requeue in parallel within the stop timeout, that `macro_shutdown_requeues` enforces the 10-attribute limit and caps retries at `MAX_SHUTDOWN_REQUEUES`, and that failed or timed-out sends never delete originals while slow or failed deletes stay bounded within `STOP_REQUEUE_TIMEOUT`. Compile-time assertions in `worker.rs` enforce the timing invariants against `ECS_STOP_TIMEOUT_SECONDS = 10` and SQS's `DelaySeconds` bounds.

## Prior art

- [#11447](https://github.com/macro-inc/macro/pull/11447) `postmortems/2026/2026-11-19-pr11447-keep-queue-messages-hidden-while-they-run-and.md`: introduced the 5 s `DRAIN_GRACE` and visibility-0 hand-back on shutdown in `services/search_processing_service/src/process/worker.rs`.
- [#11389](https://github.com/macro-inc/macro/pull/11389) `postmortems/2026/2026-11-19-pr11389-back-off-on-refused-index-writes-and-replay-the.md`: matched `REPLAY_MAX_RECEIVES = 2` in `services/search_processing_service/src/inbound/kafka_consumer/replay.rs` to the queue's `maxReceiveCount = 2`.
- [#11274](https://github.com/macro-inc/macro/pull/11274) `postmortems/2026/2026-11-18-pr11274-redeliver-the-events-a-stopping-consumer-had.md`: fixed Kafka consumer shutdown in `search_processing_service` to rewind unstarted records and drain started work without dead-lettering.
- [#13356](https://github.com/macro-inc/macro/pull/13356): raised ECS `stopTimeout` for `convert_service` to give in-flight queue workers more drain headroom on shutdown.
