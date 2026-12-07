---
name: pattern-background-jobs
description: "How work runs outside a request here — long-running worker loops with cancellation and drain, scheduled ticks from EventBridge, Postgres claims and leases with SKIP LOCKED, and domain outbox tables. Load before adding a worker, poller, sweep, cron-like schedule, retry loop, job table, or anything spawned that outlives a request."
---

# Background jobs pattern

## Role model

`crates/comms/slack_integration`: a job table claimed with `SKIP LOCKED`, leases with
heartbeats, a bounded worker on a `CancellationToken` (`inbound/src/worker.rs`),
and an outbox drained after commit
(`outbound/src/pg_slack_import_repo/channel_updates.rs`). For a periodic tick,
copy `crates/calendar/calendar_events/inbound/src/dispatch_worker.rs`.

Don't copy: an untracked `tokio::spawn` loop or one `#[tracing::instrument]`
span around a loop that never ends.

## Pick the shape

| Need | Shape | Copy |
| --- | --- | --- |
| Do X every N minutes | EventBridge rule puts a tick on an SQS queue; a worker fans the tick out into per-item messages on the same queue | `infra/stacks/cloud-storage-service/calendar-reminder-dispatch-queue.ts` + `crates/calendar/calendar_events/inbound/src/dispatch_worker.rs` |
| A sweep that fits in one invocation | Scheduled Lambda | `services/deleted_item_poller_service`, [pattern-lambda](../pattern-lambda/SKILL.md) |
| A heavy batch job | EventBridge → Lambda → ECS `RunTask` | `services/worker_trigger_service` → `services/sha_cleanup_service` |
| Jobs with state, progress, and recovery (imports, backfills) | A job table claimed with `FOR UPDATE SKIP LOCKED`, leases with heartbeats, a bounded worker | `crates/comms/slack_integration/inbound/src/worker.rs`, `crates/ai/routines/scheduled_action/outbound/src/pg_event_run_repo.rs` |
| A side effect that must not be lost when the write commits | Outbox rows written in the write's transaction, drained by a worker | `crates/comms/slack_integration/outbound/src/pg_slack_import_repo/channel_updates.rs`, `crates/email/email/core/src/backfill_jobs/outbox.rs` |
| Fire-and-forget work after a request | `TaskTracker`-tracked spawn that captures the request's span and agent correlation | `services/calendar_service/src/main.rs` (`event_broker_tracker`) |

Message transport choices are in [pattern-queues](../pattern-queues/SKILL.md).

## How we do it

- **Lifecycle.** Every loop takes a `CancellationToken` and runs on a
  `TaskTracker` (CS-61). On shutdown: stop claiming, drain in-flight work within
  the ECS stop budget (`close()` + `wait()` under a timeout), then exit. Work
  left unfinished is recovered by lease expiry or redelivery, never acknowledged
  speculatively.
- **Claims.** `SELECT … FOR UPDATE SKIP LOCKED LIMIT n` inside a short
  transaction, set an owner and lease expiry, commit, then work. Renew the lease
  with a heartbeat; a sweep reclaims expired leases. Writes after the claim check
  the lease (fencing) so a worker that lost it can't overwrite the new owner.
- **Bounded.** Concurrency, batch size, and per-operation timeouts are explicit
  constants or validated config (`WorkerConfig` in the slack worker). One bad
  item is recorded and skipped; it never stops the loop (CODING.md).
- **Retries.** Classify errors as transient (retry with backoff, bounded
  attempts) or permanent (record the failure, move on or dead-letter). Never
  wait by polling a condition (CS-66); use the queue's long poll, a
  `Notify`/channel, or a scheduled tick.
- **Idempotent.** Every step is safe to repeat: ticks and messages are delivered
  at least once, and an instance can die mid-step.
- **Traces.** One root span per round or per item, never one around the loop
  (it never closes). Spawned work parents on, or links to, the span that started
  it ([observability rule](../../rules/observability.md)).
- **Deploy.** A worker with no port is its own ECS service with no target group
  and a longer `stopTimeout`: copy
  `infra/stacks/cloud-storage-service/slack-import-worker.ts`
  ([infrastructure guide](../../../docs/development/infrastructure.md)).

## Gotchas

- Rolling deploys run old and new workers together; a new job state or message
  shape must be understood by both.
- A disabled worker may still need to run its maintenance (expired leases, DLQ
  reconciliation); the slack import worker separates enablement from
  maintenance for that reason.
- Spawned tasks lose the agent correlation context unless captured
  (`agent_correlation::context::capture`), so a routine's own writes can
  re-trigger it.
- A tick-driven fan-out must tolerate two ticks overlapping; make the sweep
  claim, not just read.

## Test

Drive the worker against fakes of its ports with
`#[tokio::test(start_paused = true)]` for time, and real sync primitives
instead of sleeps (CS-66). Claim and lease SQL gets `#[sqlx::test]` cases for
two concurrent claimers and an expired lease, plus a measured plan
([`query-writing`](../query-writing/SKILL.md)). Check shutdown: cancel mid-item
and assert the item is recoverable.
