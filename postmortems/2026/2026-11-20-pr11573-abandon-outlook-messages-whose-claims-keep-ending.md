---
pr: 11573
title: "fix(email): abandon Outlook messages whose claims keep ending unfinished"
date: 2026-11-20
area: "email"
crates:
  - "email"
  - "macro_db_client"
paths:
  - ".sqlx/query-4fa84919197b460b31e6a74db9b427150b09caabaf6b80e35acaaad70e4043c1.json"
  - "crates/email/AGENTS.md"
  - "crates/email/src/domain/mailbox.rs"
  - "crates/email/src/domain/mailbox/telemetry.rs"
  - "crates/email/src/outbound/mailbox_pg.rs"
  - "crates/email/src/outbound/mailbox_pg/test/retries.rs"
  - "crates/macro_db_client/migrations/20261120051357_email_message_reconciliation_unfinished_claims.down.sql"
  - "crates/macro_db_client/migrations/20261120051357_email_message_reconciliation_unfinished_claims.up.sql"
  - "docs/runbooks/outlook-sync.md"
severity: user-facing
source: enriched
---

# fix(email): abandon Outlook messages whose claims keep ending unfinished

[#11573](https://github.com/macro-inc/macro/pull/11573), merged 2026-11-20.

## Symptom

The same Outlook message could crash one worker after another without ever being abandoned.

## Root cause

`claim_message` counted attempts, but `message_retry` only applied after a worker returned an outcome. A crash left an expired lease with no recorded outcome.

## Fix

Count unfinished leases and abandon unread after the configured limit. Reset the count for a newer revision or after a recorded release so changed work can still run.

## How it was found

Incident data showed repeated claims of the same rows, including one claimed 166 times.

## Prevention

The mailbox retry tests cover abandoning repeated unfinished claims until the message changes.

## Prior art

None found.
