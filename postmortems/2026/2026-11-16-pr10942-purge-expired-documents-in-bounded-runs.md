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
source: enriched
---

# fix(trash): purge expired documents in bounded runs

[#10942](https://github.com/macro-inc/macro/pull/10942), merged 2026-11-16.

## Symptom

A large expired Trash backlog could exceed the deleted item poller's memory or runtime budget.

## Root cause

`get_documents_to_delete` queried every expired document at once without a leading deletion-date index. The poller published all events concurrently and queued every ID in one run.

## Fix

The migration adds an index on deletion time and ID, and `get_documents_to_delete` reads bounded keyset pages. `purge_expired_documents` caps each run and bounds publishing and delete queue batches.

## How it was found

_not recorded_

## Prevention

`deleted_item_poller/src/handler/test.rs` covers bounded purge behavior, and `sqs_client/src/document/enqueue_delete_document/test.rs` covers queue batching.

## Prior art

None found.
