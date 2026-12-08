---
pr: 14761
title: "fix(email): recover inbox removals that stall"
date: 2026-12-08
area: "email"
crates:
  - "email_core"
  - "email_outbound"
  - "email_service"
  - "macro_db_client"
paths:
  - ".sqlx/query-46d70192de51e22ae4bd870fe40a62a2da6c1d98283df6865953def9df652ee6.json"
  - ".sqlx/query-6ae1b2776a71b9d20bd21bb03b33c5b80f21a5ec4bce88d23a90f76f31158ba0.json"
  - ".sqlx/query-6b6ac3078f0352e28a287df0a651ab8f3d30f0167c702177d04bee776f57c24b.json"
  - ".sqlx/query-96284a8d407f51f144fc1a817af809daa7a45f379ed63b7d76883778d61ac0cd.json"
  - ".sqlx/query-bf3b2199ff8cc4821c61726c7cb048719f40e573342e0af1ba748df495efb888.json"
  - ".sqlx/query-eefe9909faa9b90ed379b6dbe03bbe8310b74818168fcf7697686f85c61119a7.json"
  - ".sqlx/query-f8192d0245576ee985f43f1661bdab5889c91d67e179389facb121ffb27c03de.json"
  - "crates/email/email/core/AGENTS.md"
  - "crates/email/email/core/src/mailbox/lifecycle.rs"
  - "crates/email/email/core/src/mailbox/lifecycle/recovery.rs"
  - "crates/email/email/core/src/mailbox/lifecycle/test.rs"
  - "crates/email/email/outbound/AGENTS.md"
  - "crates/email/email/outbound/src/mailbox_pg/lifecycle.rs"
  - "crates/email/email/outbound/src/mailbox_pg/lifecycle/test.rs"
  - "crates/email/email/outbound/src/mailbox_pg/lifecycle/test/recovery.rs"
  - "crates/email/email/outbound/src/mailbox_pg/purge.rs"
  - "crates/email/email/outbound/src/mailbox_pg/purge/test.rs"
  - "crates/macro_db/macro_db_client/migrations/20261208113234_email_mailbox_lifecycle_outbox_link_index.sql"
  - "crates/macro_db/macro_db_client/migrations/20261208113248_email_links_removal_cursor_index.sql"
  - "docs/architecture/email-backend.md"
  - "postmortems/2026/2026-12-08-pr14761-recover-inbox-removals-that-stall.md"
  - "services/email_service/AGENTS.md"
  - "services/email_service/src/bin/pubsub_workers/pubsub_workers.rs"
  - "services/email_service/src/mailbox_sync_worker.rs"
  - "services/email_service/src/outlook_flags.rs"
  - "services/email_service/src/outlook_flags/test.rs"
  - "services/email_service/src/server.rs"
severity: user-facing
source: written
---

# fix(email): recover inbox removals that stall

[#14761](https://github.com/macro-inc/macro/pull/14761), pending merge.

## Symptom

An inbox could remain in removal indefinitely. Microsoft subscription cleanup could keep failing, and an accepted delete message could stop being retried before its mailbox purge completed.

## Root cause

The lifecycle worker retried optional subscription cleanup without an age limit, so revocation and local deletion never became runnable. It also deleted the durable outbox row when publishing a delete succeeded, treating queue acceptance as proof of completion. A lost or exhausted delivery then left no effect for the worker to retry, and no sweep repaired older orphaned removals.

## Fix

A default-off service flag bounds failing subscription cleanup at 30 minutes (bounding each recovery-enabled cleanup attempt at two minutes inside the three-minute claim lease), retains successful delete publications with a one-hour to 24-hour resend backoff, and enables an orphan sweep every ten minutes per publisher, with an advisory lock preventing overlapping sweeps. The sweep scans indexed pages of at most 1,000 links and queues at most 100 deletes, preserving cleanup, revocation, IMAP and unknown-effect prerequisites. Final purge deletes its retained delete effects after deleting the link in the same transaction. Attempt spans distinguish successful settlement from settlement failure.

## How it was found

A removal report led to lifecycle, queue and purge inspection. Read-only aggregate evidence confirmed that the recovery predicate matched an old removal. A private large-mailbox purge measurement showed bounded memory and a roughly fifteen-minute paced purge, while database review exposed and corrected an initially unbounded orphan scan.

## Prevention

Domain tests cover default-off behavior, the cleanup age boundary, bounded cleanup attempts inside the claim lease, other effects continuing to retry or stay unbounded, capped resend delays, sweep gating and settlement telemetry. Database tests cover retained deletes, vanished links, expired/replaced cleanup leases, cleanup age and lease headroom, known and unknown prerequisites, a full blocked page followed by recoverable orphans, advisory and row-lock contention, batch limits and cursor progression. Purge tests preserve revocation work while retiring delete effects. Full-schema plans check fresh/stale statistics and custom/generic plans; concurrent index builds were tested on populated private tables.

## Prior art

- [#4343](https://github.com/macro-inc/macro/pull/4343): optional provider cleanup must not block local deletion.
- [#6163](https://github.com/macro-inc/macro/pull/6163): successfully published work can still become stranded and needs durable recovery.
- [#7914](https://github.com/macro-inc/macro/pull/7914): resume mailbox purge in bounded batches.
- [#8410](https://github.com/macro-inc/macro/pull/8410): preserve purge pacing and duplicate-delivery protection.
- [#11751](https://github.com/macro-inc/macro/pull/11751): preserve deletion-reason routing between maintenance and interactive removal.
- [#13939](https://github.com/macro-inc/macro/pull/13939) and [#12264](https://github.com/macro-inc/macro/pull/12264): unknown lifecycle effects and IMAP disconnect remain teardown prerequisites.
