---
pr: 12012
title: "fix(search): find mail by labels changed after it was indexed"
date: 2026-11-24
area: "search"
crates:
  - "email"
  - "email_db_client"
  - "email_e2e"
  - "email_service"
  - "gmail_emulator"
  - "search_processing_service"
  - "sqs_client"
paths:
  - ".sqlx/query-50039de73d0bb0a942e1cce4bd6e071254a997943d5e4b1e0b56ea33d266ae84.json"
  - "crates/email/AGENTS.md"
  - "crates/email/src/domain/backfill_jobs/worker/initialization.rs"
  - "crates/email/src/domain/backfill_jobs/worker/ports.rs"
  - "crates/email/src/domain/backfill_jobs/worker/test/fakes.rs"
  - "crates/email/src/domain/backfill_jobs/worker/test/lifecycle_fakes.rs"
  - "crates/email/src/domain/events.rs"
  - "crates/email/src/domain/events/test.rs"
  - "crates/email/src/domain/mailbox/inbox_sync.rs"
  - "crates/email/src/domain/mailbox/inbox_sync/catalog.rs"
  - "crates/email/src/domain/mailbox/inbox_sync/gmail_message.rs"
  - "crates/email/src/domain/mailbox/inbox_sync/import_ports.rs"
  - "crates/email/src/domain/mailbox/inbox_sync/ports.rs"
  - "crates/email/src/domain/mailbox/inbox_sync/test/events.rs"
  - "crates/email/src/domain/mailbox/inbox_sync/test/fakes.rs"
  - "crates/email/src/domain/mailbox/inbox_sync/test/history.rs"
  - "crates/email/src/domain/mailbox/inbox_sync/test/import_fakes.rs"
  - "crates/email/src/domain/mailbox/inbox_sync/test/imports.rs"
  - "crates/email/src/domain/mailbox/inbox_sync/test/labels.rs"
  - "crates/email/src/domain/mailbox/inbox_sync/update_labels.rs"
  - "crates/email/src/domain/mailbox/inbox_sync/upsert_message.rs"
  - "crates/email/src/domain/mailbox/projection.rs"
  - "crates/email/src/domain/message_labels.rs"
  - "crates/email/src/domain/message_labels/test.rs"
  - "crates/email/src/domain/service/thread_labels.rs"
  - "crates/email_db_client/src/labels/get.rs"
  - "crates/email_db_client/src/labels/get/test.rs"
  - "crates/email_e2e/coverage/checks.tsv"
  - "crates/email_e2e/coverage/proofs.tsv"
  - "crates/email_e2e/src/infra/sqs.rs"
  - "crates/email_e2e/tests/search.rs"
  - "crates/gmail_emulator/AGENTS.md"
  - "crates/gmail_emulator/src/lib.rs"
  - "crates/sqs_client/src/search.rs"
  - "services/email_service/Cargo.toml"
  - "services/email_service/src/bin/pubsub_workers/pubsub_workers.rs"
  - "services/email_service/src/outbound.rs"
  - "services/email_service/src/outbound/backfill_jobs/worker.rs"
  - "services/email_service/src/outbound/backfill_jobs/worker/lifecycle.rs"
  - "services/email_service/src/outbound/inbox_lifecycle/inbox_sync.rs"
  - "services/email_service/src/outbound/inbox_lifecycle/inbox_sync/import_repository.rs"
  - "services/email_service/src/outbound/thread_reindex.rs"
  - "services/email_service/src/outbound/thread_reindex/test.rs"
  - "services/search_processing_service/README.md"
severity: user-facing
source: backfilled
---

# fix(search): find mail by labels changed after it was indexed

[#12012](https://github.com/macro-inc/macro/pull/12012), merged 2026-11-24.

## Symptom

_not recorded_

## Root cause

Searching Mail for `label:<name>` or `in:<name>` missed mail whose labels changed after it was indexed. The index stores each message's label names, and three kinds of change never reached it:

- **A renamed label.** The label catalog sync stored the new name and nothing reindexed the mail carrying it. In a test mailbox a label renamed in Gmail found 0 of its 35 threads under the new name; 32 were still indexed under the old one.
- **A label that arrived with a re-sync.** Gmail often reports a label added moments after a message arrived as another upsert of that stored message. The upsert stored the labels and published nothing. Mail sent from Macro misses Gmail's `SENT`, `INBOX` and `UNREAD` labels the same way.
- **A change of only `IMPORTANT`, `SENT`, `DRAFT` or `CATEGORY_*` labels**, at Gmail or through Macro's label routes. These have no event of their own, and the importance filter reads the category labels from the index.

Outlook was not affected: its projection already requests a reindex for every message change it stores.

## Fix

```
Gmail change ──▶ inbox sync
  re-sync changed stored labels ─┐
  label diff without an event ───┼─▶ email.threads_reindex_requested (Kafka, live email lane)
  label route without an event ──┘        └─▶ thread reread, its documents rewritten
  label renamed (catalog sync) ──▶ search event queue (bulk lane) ─▶ threads reread, rewritten
```

The fix reuses the thread reindex request that Outlook's projection and contact renames already publish. No index path, mapping or event variant is new.

**Rename routing.** Reindexing a label's threads is bulk work, so it goes to the search event queue, where backfills run: 50 threads per message, under the in-flight cap (20 per task by default) that all backfills share and the pause operators can set. The live email lane stays free for new mail. Contact renames are unchanged.

**Order.** The threads are queued before the new name is stored, delivered after 60 seconds, so workers read the stored name. If reading or queueing them fails, that label keeps its old name and the next sync finds the rename again; the mailbox's sync goes on. Until the bulk work runs, at least a minute, a search for the new name finds none of the mail.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `crates/email_e2e/tests/search.rs`

## Prior art

_not recorded_
