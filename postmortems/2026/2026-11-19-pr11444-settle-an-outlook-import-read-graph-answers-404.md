---
pr: 11444
title: "fix(email): settle an Outlook import read Graph answers 404 at once"
date: 2026-11-19
area: "email"
crates:
  - "email"
paths:
  - ".sqlx/query-1d46a4c3429d6c40f61d3ccc1ae9da8bb64f15277bde285bdae47f8938011f26.json"
  - ".sqlx/query-3f4c4e1d828cb1af2f9ad0545ef57b3994e2366bd33693144ce518613398fb74.json"
  - ".sqlx/query-60ad2c9a7c037e1ffd3261cb01eba13c2f5b24ae6b8dabda8bce3dabe183fef3.json"
  - ".sqlx/query-6f8cf44e825a9d63b59ca194d9273877528b65f8b64e9384893a2597a511e70e.json"
  - ".sqlx/query-af08cfc74901a7b7d3ca21e0289db1b3508cd98dc19668c5cf9efda2c85bb9fd.json"
  - ".sqlx/query-d50e0b7495228d881bba1744e44a94b460df55bace5c9e4eafab19fed46fc63e.json"
  - "crates/email/AGENTS.md"
  - "crates/email/src/domain/mailbox.rs"
  - "crates/email/src/outbound/email_pg_repo/draft_resolution.rs"
  - "crates/email/src/outbound/email_pg_repo/draft_transfer.rs"
  - "crates/email/src/outbound/mailbox_pg/catalog.rs"
  - "crates/email/src/outbound/mailbox_pg/drafts.rs"
  - "crates/email/src/outbound/mailbox_pg/ingest.rs"
  - "crates/email/src/outbound/mailbox_pg/progress/test.rs"
  - "crates/email/src/outbound/mailbox_pg/settings.rs"
  - "crates/email/src/outbound/mailbox_pg/test.rs"
  - "crates/email/src/outbound/mailbox_pg/test/import_reads.rs"
  - "crates/email/src/outbound/mailbox_pg/test/outlook_import.rs"
  - "docs/design/outlook-email-support.md"
  - "docs/runbooks/outlook-sync.md"
severity: user-facing
source: enriched
---

# fix(email): settle an Outlook import read Graph answers 404 at once

[#11444](https://github.com/macro-inc/macro/pull/11444), merged 2026-11-19.

## Symptom

Outlook imports could wait about 90 seconds after storing the last real message.

## Root cause

Graph listed some Deleted Items entries whose immutable IDs consistently returned 404. The importer retried them using the same temporary location rule as live sync.

## Fix

Keep source information on the reconciliation lease and settle a missing import read immediately. Retain location retries for live reconciliation in `email/src/domain/mailbox.rs`.

## How it was found

_not recorded_

## Prevention

`email/src/outbound/mailbox_pg/test/import_reads.rs` and `test/outlook_import.rs` cover import read behavior and completion.

## Prior art

None found.
