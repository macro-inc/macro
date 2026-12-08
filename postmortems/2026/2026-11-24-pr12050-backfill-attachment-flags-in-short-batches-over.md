---
pr: 12050
title: "fix(email): backfill attachment flags in short batches over the table"
date: 2026-11-24
area: "email"
crates:
  - "email_db_client"
  - "email_service"
paths:
  - ".sqlx/query-1ffdd5a05ae06d89a30ddde37687125959411d52d64ede1bc1b7aec925a19007.json"
  - ".sqlx/query-2e4d3cfa2b24631e076d477e63cf8069d3482be5ffc3ad82951d97cea01c4d1c.json"
  - ".sqlx/query-a1ea666c66f6c9639bc9498c2a5077c4232b2ee142e13cc489c1450db550ccd0.json"
  - ".sqlx/query-e447665ae7d6c748b4caad74ee312fa6b3e5f13694a2a5ed59b64a23a53ce26b.json"
  - "crates/email_db_client/AGENTS.md"
  - "crates/email_db_client/src/threads/update.rs"
  - "crates/email_db_client/src/threads/update/test.rs"
  - "services/email_service/src/bin/backfill_attachment_flags/backfill_attachment_flags.rs"
  - "services/email_service/src/bin/backfill_attachment_flags/config.rs"
  - "services/email_service/src/bin/backfill_attachment_flags/process.rs"
severity: user-facing
source: enriched
---

# fix(email): backfill attachment flags in short batches over the table

[#12050](https://github.com/macro-inc/macro/pull/12050), merged 2026-11-24.

## Symptom

Backfilling attachment flags could rescan the entire attachments table for each large mailbox and hold thread locks for the duration of the mailbox update.

## Root cause

`backfill_attachment_flags` ran one grouped update per mailbox. Large mailboxes led the planner to join against a sequential attachment-table scan.

## Fix

The default tool in `backfill_attachment_flags.rs` makes one heap-order pass with short transactions, statement and lock timeouts, and skipped locked threads. The explicit mailbox mode stays bounded for canary use.

## How it was found

_not recorded_

## Prevention

`crates/email_db_client/src/threads/update/test.rs` updates coverage for setting attachment flags.

## Prior art

None found.
