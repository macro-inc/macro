---
pr: 8778
title: "fix(email): keep unconfirmed Gmail label writes through inbox sync"
date: 2026-10-28
area: "email"
crates:
  - "email"
  - "email_api_client"
  - "email_db_client"
  - "email_service"
  - "macro_db_client"
  - "models_email"
  - "sqs_client"
paths:
  - ".sqlx/query-19fa9694e53b16f5b7496271333b14edf2ed03fec3d2e31c396ad389769d4bad.json"
  - ".sqlx/query-36a51fc6aa5d7be8b96ab56176a5ca5dea5bc2cbde7a9b742c05b7bb3355ffb9.json"
  - ".sqlx/query-3d2c746b08e2d6a6cba0ff05ebf5f947a5593c747c0aa4b586b1ca75e09622d2.json"
  - ".sqlx/query-4d86a34e867a2f184c852a7a3040e4ea0cca6ff307640325618afdf5ba47fae9.json"
  - ".sqlx/query-4f031ebc497c13752284dcbf040112afdb169ce5f597da25ef205162d4759336.json"
  - ".sqlx/query-53895d46375114408f87059ccd3ce40338a6786d47cb52dcd557a801ec6164ea.json"
  - ".sqlx/query-61d951608521ac57ffbe432fd208c4b24ebb0989ea86513c80e470f9c0c580b2.json"
  - ".sqlx/query-6ba7d71306b4979b2b7fa8b4ecf525f4549e9f9facdfa9c7a59f90ca3facc4f0.json"
  - ".sqlx/query-92676e78cf8fde3c016d40a70ac3ad92ac7d1ece7bd94e4a1dc9f39833324a2c.json"
  - ".sqlx/query-a7a7bc06f4b34f14d7b506d307e19bcc80603467af6af7fafa964f386b2b992c.json"
  - ".sqlx/query-d3b1094fe292191892bed6feb715c0553384fad9e08285afc74375108201b129.json"
  - ".sqlx/query-daa957d34f4e5cb39e457ec5f4ec30f70ffddc6f134322a1422355a793b8707b.json"
  - ".sqlx/query-e6be65db250c2f9465f1b6fc8cdd26821e9ee462836eb33b45966a2f5903258f.json"
  - ".sqlx/query-f0a3a9ea4075ae17bd8ed306d6b062336927c9d12a39bc9baa970aee2f3b20ea.json"
  - "crates/email/AGENTS.md"
  - "crates/email/fixtures/email_message_star_failure.sql"
  - "crates/email/src/domain/models/label.rs"
  - "crates/email/src/domain/models/mod.rs"
  - "crates/email/src/domain/ports.rs"
  - "crates/email/src/domain/service/thread_labels.rs"
  - "crates/email/src/outbound/email_pg_repo.rs"
  - "crates/email/src/outbound/email_pg_repo/label.rs"
  - "crates/email/src/outbound/email_pg_repo/test/send_attempt/provider_draft_trash.rs"
  - "crates/email/src/outbound/email_pg_repo/test/thread_archive.rs"
  - "crates/email/src/outbound/mailbox_pg/ingest.rs"
  - "crates/email_api_client/src/domain/service.rs"
  - "crates/email_api_client/src/domain/service/messages.rs"
  - "crates/email_db_client/AGENTS.md"
  - "crates/email_db_client/src/labels/get.rs"
  - "crates/email_db_client/src/labels/get/test.rs"
  - "crates/email_db_client/src/labels/insert.rs"
  - "crates/email_db_client/src/labels/mod.rs"
  - "crates/email_db_client/src/labels/pending_writes.rs"
  - "crates/email_db_client/src/labels/pending_writes/test.rs"
  - "crates/email_db_client/src/messages/get.rs"
  - "crates/email_db_client/src/messages/insert.rs"
  - "crates/email_db_client/src/messages/insert/test.rs"
  - "crates/email_db_client/src/messages/update.rs"
  - "crates/email_db_client/src/messages/update/test.rs"
  - "crates/email_db_client/src/threads/insert.rs"
  - "crates/email_db_client/src/threads/insert/test.rs"
  - "crates/macro_db_client/migrations/20261024154458_gmail_pending_label_writes.sql"
  - "crates/models_email/src/email/service/pubsub.rs"
  - "crates/models_email/src/gmail/gmail_ops.rs"
  - "crates/models_email/src/gmail/gmail_ops/test.rs"
  - "crates/sqs_client/src/email.rs"
  - "crates/sqs_client/src/email/test.rs"
  - "services/email_service/AGENTS.md"
  - "services/email_service/fixtures/gmail_ops_label_revert.sql"
  - "services/email_service/src/api/email/messages/labels.rs"
  - "services/email_service/src/api/email/messages/labels/test.rs"
  - "services/email_service/src/pubsub/backfill/backfill_message.rs"
  - "services/email_service/src/pubsub/backfill/mod.rs"
  - "services/email_service/src/pubsub/gmail_ops/email_api_error.rs"
  - "services/email_service/src/pubsub/gmail_ops/email_api_error/test.rs"
  - "services/email_service/src/pubsub/gmail_ops/error_handlers.rs"
  - "services/email_service/src/pubsub/gmail_ops/operations/error.rs"
  - "services/email_service/src/pubsub/gmail_ops/operations/mod.rs"
  - "services/email_service/src/pubsub/gmail_ops/operations/modify_message_labels.rs"
  - "services/email_service/src/pubsub/gmail_ops/operations/modify_message_labels/test.rs"
  - "services/email_service/src/pubsub/gmail_ops/process.rs"
  - "services/email_service/src/pubsub/inbox_sync/mod.rs"
  - "services/email_service/src/pubsub/inbox_sync/operations/mod.rs"
  - "services/email_service/src/pubsub/inbox_sync/operations/pending_labels.rs"
  - "services/email_service/src/pubsub/inbox_sync/operations/pending_labels/test.rs"
  - "services/email_service/src/pubsub/inbox_sync/operations/update_labels.rs"
  - "services/email_service/src/pubsub/inbox_sync/operations/update_labels/test.rs"
  - "services/email_service/src/pubsub/inbox_sync/operations/upsert_message.rs"
  - "services/email_service/src/pubsub/inbox_sync/operations/upsert_message/test.rs"
  - "services/email_service/src/pubsub/label_write_sim/fake_gmail.rs"
  - "services/email_service/src/pubsub/label_write_sim/fake_sqs.rs"
  - "services/email_service/src/pubsub/label_write_sim/mod.rs"
  - "services/email_service/src/pubsub/label_write_sim/sim.rs"
  - "services/email_service/src/pubsub/label_write_sim/sim/generator.rs"
  - "services/email_service/src/pubsub/label_write_sim/sim/model.rs"
  - "services/email_service/src/pubsub/label_write_sim/sim/test.rs"
  - "services/email_service/src/pubsub/label_write_sim/test.rs"
  - "services/email_service/src/pubsub/label_write_sim/wiring.rs"
  - "services/email_service/src/pubsub/label_write_sim/world.rs"
  - "services/email_service/src/pubsub/mod.rs"
severity: user-facing
source: enriched
---

# fix(email): keep unconfirmed Gmail label writes through inbox sync

[#8778](https://github.com/macro-inc/macro/pull/8778), merged 2026-10-28.

## Symptom

Archived Gmail messages could reappear after an inbox sync while the archive operation was still waiting to retry.

## Root cause

Inbox sync copied provider labels over local changes while queued writes had no persistent per-label marker.

## Fix

Stage each local label change and its pending marker together under the thread label lock. Preserve marked labels during sync and clear or roll back markers as provider results arrive, without overwriting newer writes.

## How it was found

Provider rate-limit telemetry showed repeated archive attempts and writes waiting in the retry queue.

## Prevention

`email_db_client/src/labels/pending_writes/test.rs` and the email service's `inbox_sync/operations/pending_labels/test.rs` and `gmail_ops/operations/modify_message_labels/test.rs` cover pending-write state and reconciliation.

## Prior art

None found.
