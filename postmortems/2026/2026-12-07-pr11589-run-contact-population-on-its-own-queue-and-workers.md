---
pr: 11589
title: "fix(crm): run contact population on its own queue and workers"
date: 2026-12-07
area: "crm"
crates:
  - "email"
  - "email_service"
  - "email_types"
  - "email_db_client"
  - "sqs_client"
  - "email_e2e"
  - "crm"
paths:
  - "crates/aws/sqs_client/src/email.rs"
  - "crates/aws/sqs_client/src/lib.rs"
  - "crates/databases/crm/AGENTS.md"
  - "crates/email/email/core/AGENTS.md"
  - "crates/email/email/core/src/backfill_jobs/outbox.rs"
  - "crates/email/email/core/src/backfill_jobs/outbox/test.rs"
  - "crates/email/email/core/src/backfill_jobs/worker.rs"
  - "crates/email/email/core/src/backfill_jobs/worker/crm.rs"
  - "crates/email/email/core/src/backfill_jobs/worker/crm_contact.rs"
  - "crates/email/email/core/src/backfill_jobs/worker/crm_policy.rs"
  - "crates/email/email/core/src/backfill_jobs/worker/crm_user.rs"
  - "crates/email/email/core/src/backfill_jobs/worker/deferral.rs"
  - "crates/email/email/core/src/backfill_jobs/worker/deferral/test.rs"
  - "crates/email/email/core/src/backfill_jobs/worker/error_policy.rs"
  - "crates/email/email/core/src/backfill_jobs/worker/message.rs"
  - "crates/email/email/core/src/backfill_jobs/worker/ports.rs"
  - "crates/email/email/core/src/backfill_jobs/worker/process.rs"
  - "crates/email/email/core/src/backfill_jobs/worker/test.rs"
  - "crates/email/email/core/src/backfill_jobs/worker/test/crm_policy.rs"
  - "crates/email/email/core/src/backfill_jobs/worker/test/events.rs"
  - "crates/email/email/core/src/backfill_jobs/worker/test/fakes.rs"
  - "crates/email/email/core/src/backfill_jobs/worker/test/imports.rs"
  - "crates/email/email/core/src/backfill_jobs/worker/threads.rs"
  - "crates/email/email/core/src/backfill_jobs/worker/write_slot.rs"
  - "crates/email/email/core/src/crm_population.rs"
  - "crates/email/email/core/src/crm_population/backoff.rs"
  - "crates/email/email/core/src/crm_population/consume.rs"
  - "crates/email/email/core/src/crm_population/ports.rs"
  - "crates/email/email/core/src/crm_population/requests.rs"
  - "crates/email/email/core/src/crm_population/test.rs"
  - "crates/email/email/core/src/crm_population/test/fakes.rs"
  - "crates/email/email/core/src/lib.rs"
  - "crates/email/email/core/src/mailbox/inbox_sync.rs"
  - "crates/email/email/core/src/mailbox/inbox_sync/ports.rs"
  - "crates/email/email/core/src/mailbox/inbox_sync/test/fakes.rs"
  - "crates/email/email/core/src/mailbox/inbox_sync/test/imports.rs"
  - "crates/email/email/core/src/mailbox/inbox_sync/upsert_message.rs"
  - "crates/email/email/core/src/mailbox/inbox_sync/upsert_message/contacts.rs"
  - "crates/email/email_db_client/src/contacts/get.rs"
  - "crates/testing/email_e2e/AGENTS.md"
  - "crates/testing/email_e2e/coverage/checks.tsv"
  - "crates/testing/email_e2e/coverage/entrypoints.tsv"
  - "crates/testing/email_e2e/coverage/functions.toml"
  - "crates/testing/email_e2e/coverage/proofs.tsv"
  - "crates/testing/email_e2e/coverage/sources.toml"
  - "crates/testing/email_e2e/tests/crm.rs"
  - "crates/types/models/email_types/AGENTS.md"
  - "crates/types/models/email_types/src/email/service/backfill.rs"
  - "crates/types/models/email_types/src/email/service/crm_population.rs"
  - "crates/types/models/email_types/src/email/service/mod.rs"
  - "docs/CRM_EMAIL_PRIVACY.md"
  - "docs/architecture/email-backend.md"
  - "postmortems/2026/2026-12-07-pr11589-run-contact-population-on-its-own-queue-and-workers.md"
  - "services/email_service/AGENTS.md"
  - "services/email_service/src/backfill_outbox.rs"
  - "services/email_service/src/bin/pubsub_workers/pubsub_workers.rs"
  - "services/email_service/src/config.rs"
  - "services/email_service/src/outbound.rs"
  - "services/email_service/src/outbound/backfill_jobs/outbox.rs"
  - "services/email_service/src/outbound/backfill_jobs/outbox/crm.rs"
  - "services/email_service/src/outbound/backfill_jobs/outbox/crm/test.rs"
  - "services/email_service/src/outbound/backfill_jobs/outbox/crm/test/policy.rs"
  - "services/email_service/src/outbound/backfill_jobs/worker.rs"
  - "services/email_service/src/outbound/backfill_jobs/worker/effects.rs"
  - "services/email_service/src/outbound/crm_population.rs"
  - "services/email_service/src/outbound/inbox_lifecycle/inbox_sync.rs"
  - "services/email_service/src/outbound/mailbox_projection.rs"
  - "services/email_service/src/outbound/mailbox_projection/test.rs"
  - "services/email_service/src/pubsub/backfill/process.rs"
  - "services/email_service/src/pubsub/backfill/worker.rs"
  - "services/email_service/src/pubsub/crm_population/mod.rs"
  - "services/email_service/src/pubsub/crm_population/process.rs"
  - "services/email_service/src/pubsub/crm_population/process/test.rs"
  - "services/email_service/src/pubsub/crm_population/worker.rs"
  - "services/email_service/src/pubsub/inbox_sync/worker.rs"
  - "services/email_service/src/pubsub/label_write_sim/world.rs"
  - "services/email_service/src/pubsub/mod.rs"
  - "services/email_service/src/pubsub/util.rs"
  - "services/email_service/src/pubsub/util/test.rs"
  - "services/email_service/src/util/redis.rs"
  - "services/email_service/src/util/redis/backfill_write_slots.rs"
  - "services/email_service/src/util/redis/crm_population.rs"
  - "services/email_service/src/util/redis/crm_population/test.rs"
severity: user-facing
source: written
---

# fix(crm): run contact population on its own queue and workers

[#11589](https://github.com/macro-inc/macro/pull/11589), prepared 2026-12-07.

## Symptom

Large CRM consent backfills delayed unrelated mailbox imports and could exhaust
email workers and database connections.

## Root cause

Contact populations shared the email backfill queue and pool. Waiting for a
team slot occupied a worker, and four team slots could all target one mailbox.
Repeated mail from one correspondent also queued repeated population work.

## Fix

Give population its own mailbox-grouped FIFO queue, workers and capped database
pool. Take fleet admission before receiving, try team admission once, and defer
refused work. Merge correspondent requests in Redis and preserve legacy-message
forwarding during rollout.

## How it was found

Queue and worker-path inspection, followed by a synthetic consent-backfill load
comparison, showed unrelated imports competing with population work.

## Prevention

Domain tests cover admission, bounded retries, coalescing and handoff failures.
Redis tests exercise claim transitions; an email end-to-end scenario verifies
that a legacy population on backfill reaches the dedicated queue. Trace tests
verify that the consumer adopts its producer's parent before entering its span.

## Prior art

- [#11748](https://github.com/macro-inc/macro/pull/11748): Try admission once so a busy team does not hold a shared worker; its old deferral is superseded by this consumer.
- [#10214](https://github.com/macro-inc/macro/pull/10214): Bound contention and avoid holding domain locks across scans.
- [#8912](https://github.com/macro-inc/macro/pull/8912): Per-mailbox limits need a fleet-wide bound on database work.
- [#11577](https://github.com/macro-inc/macro/pull/11577): Check admission cheaply and scan history once; this change preserves that query behavior.
- [#10972](https://github.com/macro-inc/macro/pull/10972): Prior queue-isolation proposal used a Postgres ledger; this implementation uses the FIFO queue from #11574 and Redis coalescing.
