---
pr: 14915
title: "fix(email): bound thread label lookups with fenced lateral index scans"
date: 2026-12-08
area: "email"
crates:
  - "email_outbound"
paths:
  - ".sqlx/query-4fe1556d8ff81b45edd5b601b067f127844e51933d24c2c69d40339fee0dac08.json"
  - ".sqlx/query-9f89009ef196cea2edfc6022f073a2cbc15ea767afc588e902a5b8fd7c257ab9.json"
  - "crates/email/email/fixtures/email_labels_multi_inbox.sql"
  - "crates/email/email/outbound/src/email_pg_repo/preview.rs"
  - "crates/email/email/outbound/src/email_pg_repo/preview/labels_by_thread_ids.sql"
  - "crates/email/email/outbound/src/email_pg_repo/test/labels.rs"
severity: user-facing
source: written
---

# fix(email): bound thread label lookups with fenced lateral index scans

[#14915](https://github.com/macro-inc/macro/pull/14915), not yet merged.

## Symptom

Wide email preview requests (such as notification-feed pages passing several hundred thread IDs) and hovers over very large threads caused `labels_by_thread_ids` to stall for minutes on the read replica. Concurrent executions saturated replica CPU and buffer contention, stalling WAL replay and serving stale data across reads.

## Root cause

`labels_by_thread_ids` joined `email_messages` (`WHERE m.thread_id = ANY($1)`) directly to the `email_effective_message_labels` view without a lateral fence or statement timeout. Once estimated message counts grew high enough (around 450+ threads, stale table statistics, or a thread with tens of thousands of messages), the PostgreSQL planner switched from nested-loop index probes to a hash join over a full sequential scan of `email_message_labels`. Even on indexed plans, reading through the view re-probed `email_labels`, `email_pending_mailbox_state`, and `email_mailbox_settings_work` for every message-label edge before deduplicating per thread.

## Fix

Moved the query into `preview/labels_by_thread_ids.sql` using fenced `LATERAL` subqueries (`OFFSET 0`) for `email_messages`, per-message `email_pending_mailbox_state` aggregation, `email_message_labels` plus pending tag additions, `email_labels`, and queued label deletes (`LIMIT 1`), deduplicating `(thread_id, label_id)` before loading label metadata and checking reader inbox access. Added early return for empty inputs, `thread_count` on the tracing span, and a `15s` `SET LOCAL statement_timeout` inside a read-only transaction.

## How it was found

Observed during query plan reviews under stale statistics and synthetic large-thread hover benchmarks, and confirmed via read-replica query activity and traces during a replica CPU and WAL-replay lag incident.

## Prevention

Updated `test_labels_by_thread_ids_reads_labels_by_message_index` in `crates/email/email/outbound/src/email_pg_repo/test/labels.rs` to `PREPARE` the exact `.sql` file and run `EXPLAIN (FORMAT JSON) EXECUTE` with sequential scans enabled on both custom and generic plans against a 450-thread batch plus a 5,000-message thread, asserting index conditions on `email_messages`, `email_message_labels`, and `email_pending_mailbox_state`. Added a multi-inbox visibility, duplicate-thread, and partial-message pending-removal regression test, plus `test_labels_by_thread_ids_matches_effective_message_labels_view` pinning equivalence with `email_effective_message_labels`.

## Prior art

- [#10038](https://github.com/macro-inc/macro/pull/10038): `attachments_by_thread_ids` hit the same planner flip to a full scan of `email_attachments` on wide notification-feed pages and solved it with `UNNEST` and fenced `CROSS JOIN LATERAL (... OFFSET 0)` subqueries.
- [#8343](https://github.com/macro-inc/macro/pull/8343): rewrote `email_effective_message_labels` as a `UNION ALL` of bare tables so callers' `message_id` joins could push into its branches.
- [#12043](https://github.com/macro-inc/macro/pull/12043) `postmortems/2026/2026-11-24-pr12043-show-made-labels-only-to-readers-who-manage-the.md`: added the `OFFSET 0` reader-visibility fence on `labels_by_thread_ids` and noted that stale statistics on `email_message_labels` still triggered full scans on large thread batches.
- [#11428](https://github.com/macro-inc/macro/pull/11428): bounded explicit-ID CRM label lookups with fenced per-ID probes to avoid stale-statistics full scans.
