# reminders

## What it is

Part of the Email feature. Private email snoozes: durable inbox
restoration, scheduled dispatch, and notification delivery, plus email
follow-up reminders.

## Start here

- `core/src/lib.rs` module list: `email_collection` (snooze/restore) and
  `email_followup` (follow-up reminders), each with its own `service.rs`.
- `core/src/service/dispatch.rs`: the recurring dispatch loop shared by both.
- `inbound/src/dispatch_worker.rs`: the queue worker entry point (`dispatch` feature).
- `outbound/src/pg_reminders_repo.rs`: Postgres repo, split by sub-area.

## Scope

- Owns: email snooze scheduling/restoration, email follow-up reminders, and
  their dispatch/notification delivery.
- Not here: the Reminders *view* in the web app, or general task reminders →
  `apps/web`.

## Boundaries

- Depends on: `entity_access` (ports), `email` (ports), `notification` /
  `model_notifications` (the `notify` feature), `macro_uuid`/`sqlx` (`postgres`).
- Used by: `memory`.

## Recipes

- Add a new reminder kind: `core/src/models.rs` (model) → new
  `core/src/<kind>/service.rs` → `outbound/src/pg_reminders_repo/<kind>.rs` →
  wire into `core/src/service/dispatch.rs`.
- Change dispatch behavior: `core/src/service/dispatch.rs` →
  `inbound/src/dispatch_worker.rs` → `outbound/src/sqs_dispatch_queue.rs`.

## Checks

- `cargo test -p reminders_core -p reminders_inbound -p reminders_outbound --all-features` (`SQLX_OFFLINE` unset). The
  Postgres tests sit behind the `postgres` feature; the Outlook follow-up tests
  there run the real `email` service over Postgres.

## Related

- Skill: `cloud-storage-hexagonal-architecture` · Rules: `.agents/rules/rust/architecture.md`
