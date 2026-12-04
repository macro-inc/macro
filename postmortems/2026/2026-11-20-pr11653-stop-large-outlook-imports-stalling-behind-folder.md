---
pr: 11653
title: "fix(email): stop large Outlook imports stalling behind folder polls"
date: 2026-11-20
area: "email"
crates:
  - "email"
  - "email_service"
  - "macro_db_client"
paths:
  - ".sqlx/query-b3f771b0fe95804d21c52f1c0f77f92817210fb48dbf972beae01cbaa2551d57.json"
  - ".sqlx/query-ddcdd7362256147a22a6bdfe630dd7c449ca20b896c7fd7321ab63e0290352c0.json"
  - "crates/email/AGENTS.md"
  - "crates/email/src/domain/mailbox.rs"
  - "crates/email/src/domain/mailbox/telemetry.rs"
  - "crates/email/src/outbound/mailbox_pg.rs"
  - "crates/email/src/outbound/mailbox_pg/test.rs"
  - "crates/email/src/outbound/mailbox_pg/test/claim_order.rs"
  - "crates/email/src/outbound/mailbox_pg/test/import_pacing.rs"
  - "crates/email/src/outbound/mailbox_pg/watches.rs"
  - "crates/email/src/outbound/mailbox_pg/watches/test.rs"
  - "crates/macro_db_client/migrations/20261120173819_email_sync_streams_import_round_claim_index.down.sql"
  - "crates/macro_db_client/migrations/20261120173819_email_sync_streams_import_round_claim_index.up.sql"
  - "docs/runbooks/outlook-sync.md"
  - "services/email_service/src/mailbox_sync_worker/test.rs"
severity: user-facing
source: enriched
---

# fix(email): stop large Outlook imports stalling behind folder polls

[#11653](https://github.com/macro-inc/macro/pull/11653), merged 2026-11-20.

## Symptom

A busy Outlook mailbox could stall during import, with its message queue draining between folder pages.

## Root cause

Change notifications reset due times even for already eligible streams. New import pages also waited behind polling for finished folders.

## Fix

Preserve the older due time when applying notifications. Give eligible import rounds a faster claim path while retaining live priority and the queued-message cap.

## How it was found

_not recorded_

## Prevention

Added scheduling and notification cases in `mailbox_pg/test/claim_order.rs`, `test/import_pacing.rs`, and `watches/test.rs`.

## Prior art

None found.
