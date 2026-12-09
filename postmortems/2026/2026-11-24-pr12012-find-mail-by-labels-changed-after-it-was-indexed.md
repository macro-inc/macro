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
source: enriched
---

# fix(search): find mail by labels changed after it was indexed

[#12012](https://github.com/macro-inc/macro/pull/12012), merged 2026-11-24.

## Symptom

Mail search by label could miss messages whose Gmail label names or assignments changed
after indexing.

## Root cause

Label catalog renames and label changes during stored-message upserts updated the
database without asking search to refresh. Some system and category label changes also
lacked a semantic event.

## Fix

`crates/email/src/domain/events.rs` exposes the thread reindex request for live label
changes lacking another event. Gmail sync, label writes, and catalog sync request
reindexing, with renamed labels sending affected threads through the bulk queue.

## How it was found

After a test mailbox label was renamed, search found none of its 35 threads under the
new name and still found 32 under the old name.

## Prevention

`crates/email/src/domain/events/test.rs`, inbox-sync tests, and
`crates/email/src/domain/message_labels/test.rs` cover reindex triggers.
`crates/email_e2e/tests/search.rs` and
`services/email_service/src/outbound/thread_reindex/test.rs` cover the indexing flow.

## Prior art

None found.
