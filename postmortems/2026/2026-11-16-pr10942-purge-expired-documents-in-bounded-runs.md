---
pr: 10942
title: "fix(trash): purge expired documents in bounded runs"
date: 2026-11-16
area: "trash"
crates:
  - "deleted_item_poller"
  - "macro_db_client"
  - "sqs_client"
paths:
  - ".sqlx/query-47fb0faaa3568c45ff7abcc6b1b1229d7042950891759db010a27c5a18ed2909.json"
  - ".sqlx/query-b8554630f02068665a61580e9a24fc55c67c28964593a6b7375deab5b33ee64b.json"
  - ".sqlx/query-cc3265b44463a68e525f37db0e1c57eaf3d7fead2bcf425d6a598c4e9bd35b33.json"
  - "Cargo.lock"
  - "crates/macro_db_client/AGENTS.md"
  - "crates/macro_db_client/migrations/20261116205235_document_deleted_at_id_index.sql"
  - "crates/macro_db_client/src/document/get_all_documents.rs"
  - "crates/sqs_client/Cargo.toml"
  - "crates/sqs_client/src/document/enqueue_delete_document.rs"
  - "crates/sqs_client/src/document/enqueue_delete_document/test.rs"
  - "infra/stacks/deleted-item-poller/lambda.ts"
  - "services/deleted_item_poller/AGENTS.md"
  - "services/deleted_item_poller/Cargo.toml"
  - "services/deleted_item_poller/src/handler.rs"
  - "services/deleted_item_poller/src/handler/test.rs"
  - "services/deleted_item_poller/src/handler/test/fixtures/expired_documents.sql"
severity: user-facing
source: backfilled
---

# fix(trash): purge expired documents in bounded runs

[#10942](https://github.com/macro-inc/macro/pull/10942), merged 2026-11-16.

## Symptom

_not recorded_

## Root cause

The deleted item poller runs every four hours. Each run read every document trashed more than 30 days ago in one query with no limit. No index leads on `"deletedAt"`, so that query scans the whole `Document` table. The run then published one `document.purged` event per document all at once (`join_all`) and queued every id for storage deletion in the same run.

That holds for a few hundred thousand expired documents. A planned cleanup will move millions of documents into Trash, and 30 days later all of them reach this poller in one run. The Lambda has 256 MB and 120 s. It would hold every id in memory and start millions of publishes at once, and it cannot finish. EventBridge invokes it asynchronously, so a failed or timed-out run was also retried twice within minutes, and each retry sent again whatever had already gone out.

## Fix

```
every 4 h, one run:
  page = up to 1,000 oldest expired documents after the cursor   (idx_document_deleted_at_id)
  ├─ publish their document.purged events, wait for delivery
  ├─ queue only the delivered ids: SQS batches of 10, 8 in flight
  └─ repeat until 50,000 documents, no expired documents left,
     or 30 s before the Lambda deadline
  then read one more row: the oldest expiry left for the next run
```

Purge semantics do not change. The same documents expire after the same 30 days, and each gets the same purge event and the same delete queue message. What changes is how many go per run and how they are batched.

- **Per-run cap: 50,000 documents.** A backlog drains at up to 300,000 documents a day, so a few million take one to two weeks. The cap and the page size are one constant (`DOCUMENT_PURGE_LIMITS`).
- **Why the cap is that low.** A document stays in trash until the storage service's delete worker removes it. Ids that are still queued when the next run starts are found again and queued twice. The delete worker runs one loop on every document storage task (three at minimum, `infra/stacks/cloud-storage-service`). Each loop receives up to ten messages, handles them concurrently, then receives again. In dev traces of that worker's `handle` span over the last 30 days, one message took 0.8 s at the median, 1.7 s at p90 and 3.3 s at p99. Even with every round of ten as slow as the p99 message, three tasks clear about 125,000 messages in four hours, two and a half times a run's cap. One run's messages need 3.5 deletes a second over four hours.
- **If the worker falls behind**, the next run queues the leftover ids again. The second message for an already-deleted document fails in the worker (`get_deleted_document_info` finds no row), is redelivered until `maxReceiveCount` (5), and lands in the delete queue's dead-letter queue, which raises that queue's alarm. Nothing is lost or deleted twice: the first message already removed the row and the stored files. The cap also limits each run's burst of `delete_by_query` calls on the search consumer, which shares partitions with live indexing.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
