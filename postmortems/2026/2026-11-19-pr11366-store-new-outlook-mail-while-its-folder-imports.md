---
pr: 11366
title: "fix(email): store new Outlook mail while its folder imports"
date: 2026-11-19
area: "email"
crates:
  - "email"
  - "email_api_client"
  - "email_e2e"
  - "email_service"
  - "macro_db_client"
  - "outlook_emulator"
paths:
  - ".sqlx/query-144e48544772dafc6d6c1ffaaedb4fe8e1944a450c5befeeefc8f7c3cf3207b5.json"
  - ".sqlx/query-21af71b96f2c4708d1a8822d796424dc3c67afa4eb4da9be4d995d130ecdb1c5.json"
  - ".sqlx/query-395166f9c345aa6e2d4a27cd5fd08945253fae434c01742205f0782dda4aa567.json"
  - ".sqlx/query-5ad287068236c00281ddcf5362b6894636a0bf6c25f941c8f7ca3e6cb8d49135.json"
  - ".sqlx/query-6096feeb31cffc25867e88ee2bcf62ba073476dc7323091f7cad35c5fb89de16.json"
  - ".sqlx/query-81feea544aa2baccf8a2d7d82f5835f7b3295d7ad2826b52cd751b906e2f8d1f.json"
  - ".sqlx/query-9e9fe14cbd328f597fe09d4b7cf61be3ded5d42adf15e14549f512a642cdfaf1.json"
  - ".sqlx/query-cdddfec3dbb24b21c1ccd6ee10327554b91c5f8b3812905842f5be7001544a3f.json"
  - ".sqlx/query-cf9fc02a5a71c342243bcf0abd3f5bfdc463a16fa7de8cbfcf284c0a83cc59bb.json"
  - ".sqlx/query-d17ca67b5ccb0c057eb52c3d971280e123d2e4a194139ac107ddd904c4bc22ec.json"
  - ".sqlx/query-db66c82150238643992ec5c3096d88c5eb992b9961347482b0846b66e5baa819.json"
  - ".sqlx/query-fdfe45dbf57bf24956913868fd1a4191d04b4225af8888196aefc2a6ead8e618.json"
  - "Cargo.lock"
  - "crates/email/AGENTS.md"
  - "crates/email/Cargo.toml"
  - "crates/email/src/domain/mailbox.rs"
  - "crates/email/src/domain/mailbox/live_pass.rs"
  - "crates/email/src/outbound/mailbox_pg.rs"
  - "crates/email/src/outbound/mailbox_pg/catalog.rs"
  - "crates/email/src/outbound/mailbox_pg/commands/test.rs"
  - "crates/email/src/outbound/mailbox_pg/contacts.rs"
  - "crates/email/src/outbound/mailbox_pg/drafts/test.rs"
  - "crates/email/src/outbound/mailbox_pg/lifecycle.rs"
  - "crates/email/src/outbound/mailbox_pg/lifecycle/test.rs"
  - "crates/email/src/outbound/mailbox_pg/progress/test.rs"
  - "crates/email/src/outbound/mailbox_pg/reimport.rs"
  - "crates/email/src/outbound/mailbox_pg/reimport/test.rs"
  - "crates/email/src/outbound/mailbox_pg/test.rs"
  - "crates/email/src/outbound/mailbox_pg/test/import_pacing.rs"
  - "crates/email/src/outbound/mailbox_pg/test/import_reads.rs"
  - "crates/email/src/outbound/mailbox_pg/test/live_pass.rs"
  - "crates/email/src/outbound/mailbox_pg/test/outlook_import.rs"
  - "crates/email/src/outbound/mailbox_pg/test/retries.rs"
  - "crates/email/src/outbound/mailbox_pg/watches.rs"
  - "crates/email/src/outbound/mailbox_pg/watches/test.rs"
  - "crates/email_api_client/AGENTS.md"
  - "crates/email_api_client/src/domain/models/provider.rs"
  - "crates/email_api_client/src/domain/ports/mailbox.rs"
  - "crates/email_api_client/src/domain/service/mailbox.rs"
  - "crates/email_api_client/src/outbound/outlook/sync.rs"
  - "crates/email_api_client/src/outbound/outlook/sync/test.rs"
  - "crates/email_api_client/src/outbound/outlook/test.rs"
  - "crates/email_e2e/AGENTS.md"
  - "crates/email_e2e/coverage/checks.tsv"
  - "crates/email_e2e/coverage/entrypoints.tsv"
  - "crates/email_e2e/coverage/proofs.tsv"
  - "crates/email_e2e/src/macro_services.rs"
  - "crates/email_e2e/src/stack.rs"
  - "crates/email_e2e/tests/sync_backfill.rs"
  - "crates/macro_db_client/migrations/20261118174721_outlook_live_pass_stream_kind.sql"
  - "crates/macro_db_client/migrations/20261118174722_validate_outlook_live_pass_stream_kind.sql"
  - "crates/macro_db_client/migrations/20261118222944_outlook_folder_round_started_at.sql"
  - "crates/outlook_emulator/AGENTS.md"
  - "crates/outlook_emulator/src/fault.rs"
  - "crates/outlook_emulator/src/graph.rs"
  - "crates/outlook_emulator/src/graph/messages.rs"
  - "crates/outlook_emulator/src/mailbox.rs"
  - "crates/outlook_emulator/src/mailbox/delta.rs"
  - "crates/outlook_emulator/src/oauth.rs"
  - "crates/outlook_emulator/src/odata.rs"
  - "crates/outlook_emulator/src/state.rs"
  - "crates/outlook_emulator/src/test.rs"
  - "crates/outlook_emulator/src/test/delta_query.rs"
  - "crates/outlook_emulator/src/test/faults.rs"
  - "crates/outlook_emulator/src/test/sync.rs"
  - "docs/runbooks/outlook-sync.md"
  - "services/email_service/AGENTS.md"
  - "services/email_service/Cargo.toml"
  - "services/email_service/src/bin/pubsub_workers/pubsub_workers.rs"
  - "services/email_service/src/config.rs"
  - "services/email_service/src/mailbox_sync_worker.rs"
  - "services/email_service/src/mailbox_sync_worker/test.rs"
  - "services/email_service/src/outbound/email_api/microsoft.rs"
severity: user-facing
source: backfilled
---

# fix(email): store new Outlook mail while its folder imports

[#11366](https://github.com/macro-inc/macro/pull/11366), merged 2026-11-19.

## Symptom

_not recorded_

## Root cause

An Outlook folder's import round is one Graph message-delta round, and a
round lists only what the folder held when it started: mail that arrives
while it runs is listed only once the round reaches its end. Imports are
paced, so a large folder stays in its import round for hours and its new
mail waits as long. The folder looks frozen after a first connect, a resync
or a re-import. A backfill should never hold back incoming mail, and it
should fill newest first so current mail is there to act on at once.

Gmail does not have this gap: its history sync runs beside its backfill.

## Fix

Behind the backend flag `enable-outlook-import-live-pass`, an import round
reads newest first, and a second, small delta round beside it lists only
the folder's new mail:

```
folder stream (kind mail_folder, initial_complete = false)
  first page ─► commit_page ─► open_live_pass        (link lock; only while the round runs)
  later pages, newest first, paced by pace_import    (Import budget)
  checkpoint ─► commit_page deletes the live pass    (same transaction)

live pass (kind mail_folder_live, initial_complete = true)
  claimed before any folder stream
  delta $filter=receivedDateTime ge (round start - 5 min)
    ─► live reconciliation rows (Live budget, never paced) ─► stored as new mail
  woken by change notifications, polled every 2 minutes like a synced folder
```

Because the pass is itself a delta round, later changes to that mail made in
Outlook (read, moved, deleted) reach Macro during the import too. The five
minutes of look-back cover mail Exchange dated just before the round started
but that reached the folder after the round's snapshot; mail the round lists
as well merges into one reconciliation row.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `crates/email_e2e/tests/sync_backfill.rs`

## Prior art

_not recorded_
