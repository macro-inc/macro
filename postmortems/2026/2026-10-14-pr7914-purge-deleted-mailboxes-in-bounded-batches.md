---
pr: 7914
title: "fix(email): purge deleted mailboxes in bounded batches"
date: 2026-10-14
area: "email"
crates:
  - "email_db_client"
  - "email_service"
  - "macro_db_client"
paths:
  - ".sqlx/query-0fb4770d4efebb0884648f05d96d18b872a3f2d9bb9282605d1a42232ad66f25.json"
  - ".sqlx/query-1737b467f32485d1c1bbb1bc9e4bec8d2e8d0f4df724c29e243281f376d40c3d.json"
  - ".sqlx/query-18f484857d5b6d140bfe2e78fce5632c78c630fddf249f0d53261e601969889b.json"
  - ".sqlx/query-2c338c2ef57859ba1e52826a8f3a6f88eb6a033d8a654cae8d2d8c6171caa92f.json"
  - ".sqlx/query-34c23bace03122ae7b210604dd7b780a517764af6add91391add20a506ae8df3.json"
  - ".sqlx/query-4ed916398df41da55ee3c7f8f3c2bef8873244b3ec8719db7c6f5ca6884497bf.json"
  - ".sqlx/query-5ac51156caa0acb7799e831ee5bd997fba3d4931b47d83a3568fc2ae6cb6c72f.json"
  - ".sqlx/query-5daaed9025e5104c8d6888ce6892f5b170025d006a5d2c965b73760825a9d7cf.json"
  - ".sqlx/query-6292ff5634441f63f6211453d0243ace417ab20d63c98c2c2dc1f24c4ae44c25.json"
  - ".sqlx/query-642ef618920627da606566be75196fde0dcc1fbd79953eb9792a7e0de4af83f7.json"
  - ".sqlx/query-6755a6c598094aa312f912730751afa0e82b15ec2d74bca911e8e617a51c1534.json"
  - ".sqlx/query-9ffed25f4e006eb1bd06d834743632fc08829762b7105fdadd7268b32a11c19b.json"
  - ".sqlx/query-aa2d7beef1886fc3dd36f7af190686722b0a43bce9e9c47e1b8d96c7ecc22a66.json"
  - ".sqlx/query-b030f985dbefdf6ad8028094394968842d9cfcc9401ac8f915564b531bef29c5.json"
  - ".sqlx/query-b122972e4f1bc3551f1a6e430087d03eae249966b4fb5727a12510d03ae4bbdf.json"
  - ".sqlx/query-bf5169741be9bd205bf19efbd3065fd19067315a06be6a199db041f748e41c5d.json"
  - ".sqlx/query-c38ec3118465613ec5abbcbad8bb372a53489255d52806c857dd0a707f057749.json"
  - ".sqlx/query-d28d9b6369040ce97cb2f8a6111eb4c90e27c898275a2407bdc86096067f7670.json"
  - ".sqlx/query-d350f57aa94a8db9b4db04d51cd4e350e919ee5484e2f6a7270366e79a336afc.json"
  - ".sqlx/query-d5425557288adba8f620aa402056f9642ca989044c436936e6f75d16231b97d2.json"
  - ".sqlx/query-e7f15ca0310d43cb4d85b86c938d19c10e04d8f8624ab1f7651f448ea2e6fa81.json"
  - ".sqlx/query-f5cb86aaf6e3eda9e35c3733206072b3dd1dd26718305bec2e6888634458f206.json"
  - "crates/email_db_client/fixtures/purge_link.sql"
  - "crates/email_db_client/src/links/delete.rs"
  - "crates/email_db_client/src/links/delete/test.rs"
  - "crates/email_db_client/src/links/insert.rs"
  - "crates/email_db_client/src/links/update.rs"
  - "crates/macro_db_client/migrations/20261012153820_email_links_deleting_at.down.sql"
  - "crates/macro_db_client/migrations/20261012153820_email_links_deleting_at.up.sql"
  - "services/email_service/src/pubsub/link_manager/process.rs"
severity: user-facing
source: backfilled
---

# fix(email): purge deleted mailboxes in bounded batches

[#7914](https://github.com/macro-inc/macro/pull/7914), merged 2026-10-14.

## Symptom

_not recorded_

## Root cause

On the production primary, `DELETE FROM email_links WHERE id = $1` (sig `60d8d522284909c7`) was **37.9% of all write time** over the last week: 632 calls, avg 150 s, max ~93 min. It is one transaction that cascades through threads, messages, labels, recipients and attachments. That produced WAL bursts up to 59 MB/s, forced checkpoints, transactions open for up to 84 min (holding back xmin), and a row lock on `email_links` that reauth paths queued behind for minutes.

## Fix

**Mark first, then purge incrementally.** `handle_delete` now starts with `mark_link_deleting` instead of `update_link_sync_status(false)`. It sets a new nullable `email_links.deleting_at` and `is_sync_active = false`; it is idempotent and doesn't rewrite an already-marked row. The rest of the teardown order is unchanged, and the old cascading delete is replaced by `purge_link`:

1. **Messages, with the threads they finish.** `PurgeBatchSizes::messages` per transaction, walking the link's messages in `thread_id` order from a cursor (index range scan on `idx_email_messages_link_id_thread_id_date_asc`). Deepest children go first: `email_message_labels`, `email_message_recipients`, detach `email_attachments_sfs`, `email_attachments`, `email_scheduled_messages`, then `email_messages`. Every thread whose last message the batch removed is deleted in the same transaction, along with its `email_user_history`. A thread that continues past the batch boundary is kept until a later batch removes its last message.
2. **Leftover threads**, `PurgeBatchSizes::threads` per batch. These are threads that never had messages, plus anything a straggling sync wrote mid-purge.
3. **Contacts**, `PurgeBatchSizes::contacts` per batch, walking `(link_id, email_address)` (the unique index) from a cursor.
4. **The `email_links` row last**, only if it is marked. Its cascade only has small per-link tables left (settings, gmail history, sync tokens, labels, filters, client-id mappings, CRM sources, calendar rows).

**Why keyset cursors instead of a repeated `LIMIT n`.** Deleted rows stay in the index until vacuum. While any older snapshot holds back the xmin horizon (the exact condition this purge exists to fix), those entries also can't be marked dead. A repeated `SELECT … WHERE link_id = $1 LIMIT n` would rescan every entry the earlier batches deleted, so a large mailbox would cost quadratic index work. Each batch starts where the last one ended, so the total work is linear.

Every batch is its own short transaction and takes `pg_advisory_xact_lock('email_link_purge:<id>')`.
- **Rerun after a crash:** it starts from the beginning of whatever is left. Already-deleted rows are simply gone, so nothing is redone.
- **Duplicate SQS delivery:** each batch finds nothing and the final delete affects 0 rows.
- **Concurrent workers on the same link:** they take turns batch by batch, so they don't deadlock on shared rows. Each worker's cursor only skips rows that are already gone.

Thread and user-history deletes are scoped to `link_id` too, so a batch can never touch another link's rows.

**SFS rows are detached, not deleted.** `email_sfs_delete_handler` finds files to remove by looking for `attachment_id IS NULL`. Deleting those rows would leak the stored files, so the purge sets `attachment_id` to NULL, which is the same end state the FK's `SET NULL` produced before.

**Sync can't resume on a link being deleted.**
- `update_link_sync_status(true)` no longer re-enables a marked link.
-

_Truncated; see [the PR](https://github.com/macro-inc/macro/pull/7914)._

## How it was found

_not recorded_

## Prevention

New `#[sqlx::test]` DB tests in `crates/email_db_client/src/links/delete/test.rs`, using a `purge_link.sql` fixture with two mailboxes (one purged, one that must survive). Each mailbox has 10 threads × 3 messages plus an empty thread, reply chains, labels, recipients, attachments with SFS rows, history and a scheduled send:
- `purge_removes_all_link_data_in_batches`: a full purge with tiny batches (multi-batch, partial last batch). Every per-link table ends up empty, the other mailbox is untouched, and the purged link's SFS rows are detached.
- `purge_resumes_after_an_interrupted_run`: two message batches, then a "crash". A rerun finishes the job and reports only what it removed. A duplicate run afterwards is a no-op.
- `message_batches_keep_a_thread_until_its_last_message_is_gone`: with a batch smaller than a thread, the thread and its history survive the first batch and are deleted by the batch that removes its last message.
- `concurrent_purges_of_one_link_both_succeed`: two concurrent purges of the same link with different batch sizes. Both succeed, exactly one deletes the row, and nothing is double-counted.
- `sync_does_not_resume_on_a_link_being_deleted`: after marking, neither `update_link_sync_status(true)` nor a reconnect `upsert_link` turns sync back on. Re-marking keeps the original `deleting_at`. After the purge, a reconnect creates a fresh, syncing link.
- `purge_of_a_missing_link_is_a_no_op`.

Locally, against Postgres migrated to current main: `cargo test -p email_db_client` (276 passed) and `cargo test -p email_service` (134 passed). Offline `cargo clippy -p email_db_client -p email_service --all-features -D warnings` and `just check` pass. `EXPLAIN` confirms both keyset selects are index range scans.


<div><a href="https://cursor.com/agents/bc-4592ffb1-48c9-548a-acab-f01cc3e05deb?cursor_ref=pr_footer&cursor_cta=open_in_web"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-web-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-web-light.png"></picture></a>&nbsp;<a href="https://cursor.com/background-agent?bcId=bc-4592ffb1-48c9-548a-acab-f01cc3e05deb&cursor_ref=pr_footer&cursor_cta=open_in_cursor"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-cursor-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-cursor-light.png"></picture></a>&nbsp;</div>

## Prior art

_not recorded_
