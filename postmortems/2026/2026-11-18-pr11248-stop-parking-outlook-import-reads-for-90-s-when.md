---
pr: 11248
title: "fix(email): stop parking Outlook import reads for 90 s when busy"
date: 2026-11-18
area: "email"
crates:
  - "calendar_service"
  - "email"
  - "email_api_client"
  - "email_service"
  - "macro_db_client"
paths:
  - ".sqlx/query-320513b1f3edf65cf0650b937090cc4fe1580a8d30a6e49bbf82031460426a74.json"
  - ".sqlx/query-43d3ba91993e0ca91a2f306d9deae5c35e8d8cee8c31245f1b8a452592d7e2e2.json"
  - ".sqlx/query-bec71846da0a7773845df84af3c84e0b6e56a5ee6d0994da06d31eefd20a42b7.json"
  - "crates/email/AGENTS.md"
  - "crates/email/src/domain/mailbox.rs"
  - "crates/email/src/domain/mailbox/telemetry.rs"
  - "crates/email/src/outbound/mailbox_pg.rs"
  - "crates/email/src/outbound/mailbox_pg/progress/test.rs"
  - "crates/email/src/outbound/mailbox_pg/test.rs"
  - "crates/email/src/outbound/mailbox_pg/test/import_pacing.rs"
  - "crates/email/src/outbound/mailbox_pg/test/import_reads.rs"
  - "crates/email/src/outbound/mailbox_pg/test/retries.rs"
  - "crates/email_api_client/AGENTS.md"
  - "crates/email_api_client/src/outbound/microsoft_gate.rs"
  - "crates/email_api_client/src/outbound/microsoft_gate/test.rs"
  - "crates/macro_db_client/migrations/20261118101003_email_message_reconciliation_import_queued_index.sql"
  - "docs/runbooks/outlook-sync.md"
  - "infra/stacks/monitoring/monitors/outlook-sync.ts"
  - "services/calendar_service/src/main.rs"
  - "services/email_service/AGENTS.md"
  - "services/email_service/src/bin/pubsub_workers/pubsub_workers.rs"
  - "services/email_service/src/composition/api.rs"
  - "services/email_service/src/mailbox_sync_worker.rs"
  - "services/email_service/src/mailbox_sync_worker/test.rs"
  - "services/email_service/src/pubsub/link_manager/worker.rs"
severity: user-facing
source: enriched
---

# fix(email): stop parking Outlook import reads for 90 s when busy

[#11248](https://github.com/macro-inc/macro/pull/11248), merged 2026-11-18.

## Symptom

Initial Outlook sync could take minutes for a small mailbox even though provider requests usually completed quickly.

## Root cause

On concurrency refusal, the Redis gate deferred requests until the old permit lease expired. Parked folder pages also stopped producing new import work.

## Fix

Use a one-second concurrency retry and distinct live and import budgets backed by the same mailbox state. Bound waiting for import slots and pace first-round folder paging with the import backlog.

## How it was found

_not recorded_

## Prevention

Added mailbox pacing and read cases in `mailbox_pg/test/import_pacing.rs` and `import_reads.rs`, and gate coverage in `email_api_client/src/outbound/microsoft_gate/test.rs`.

## Prior art

None found.
