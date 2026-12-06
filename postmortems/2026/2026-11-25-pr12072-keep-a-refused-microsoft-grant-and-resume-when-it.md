---
pr: 12072
title: "fix(email): keep a refused Microsoft grant and resume when it works"
date: 2026-11-25
area: "email"
crates:
  - "authentication_service"
  - "email"
  - "macro_db_client"
paths:
  - ".sqlx/query-030267ec13c7a2497e66104f86c63c897756ad442fb93e9bfd93fffa635b9348.json"
  - ".sqlx/query-1547bc0f82313a058615d33f3abb4f17a0c4549c10d1f19dc51b3e839610bb96.json"
  - ".sqlx/query-6b4576dfec342e5f439537bdb8a7821c691b91ddd71d1b5c77b2c68c49139120.json"
  - ".sqlx/query-73f460a9777771a7ed289022c8f959213a716978431e4b70a0e5dc9d8112257a.json"
  - ".sqlx/query-788105aad74948f603dcf0faa02c3ff25f0576988ecfdf853ffe6e35c1d5a66a.json"
  - ".sqlx/query-91bc95c00338871c657076c9f29441a353121f47a590f5a86b0b6f9a56aac90e.json"
  - ".sqlx/query-a59cafd0bcdc079b5736a7b424c06dd572a59d55eb74f29c15d1e9ee08de1f0d.json"
  - ".sqlx/query-e4b5381d4fe75c2a670177ba04ba9f713240dc2ef3fa8d0f96133b0664520624.json"
  - "crates/email/AGENTS.md"
  - "crates/email/src/domain/mailbox.rs"
  - "crates/email/src/outbound/mailbox_pg/catalog.rs"
  - "crates/email/src/outbound/mailbox_pg/test.rs"
  - "crates/email/src/outbound/mailbox_pg/test/outlook_import.rs"
  - "crates/email/src/outbound/mailbox_pg/test/reauthorization.rs"
  - "crates/email/src/outbound/mailbox_pg/test/retries.rs"
  - "crates/macro_db_client/migrations/20261124213120_microsoft_grant_refresh_refused_at.sql"
  - "docs/runbooks/outlook-sync.md"
  - "services/authentication_service/AGENTS.md"
  - "services/authentication_service/src/domain/microsoft.rs"
  - "services/authentication_service/src/domain/microsoft/test.rs"
  - "services/authentication_service/src/outbound/microsoft/repository.rs"
  - "services/authentication_service/src/outbound/microsoft/repository/test.rs"
severity: user-facing
source: enriched
---

# fix(email): keep a refused Microsoft grant and resume when it works

[#12072](https://github.com/macro-inc/macro/pull/12072), merged 2026-11-25.

## Symptom

An Outlook mailbox could stay disconnected after Microsoft stopped refusing its refresh.

## Root cause

A refusal permanently revoked the grant and all claims skipped links marked as needing reauthorization.

## Fix

Record a temporary refusal instead of revocation and allow refresh again after an hour. Have folder catalog discovery probe the affected mailbox and clear reauthorization state when it recovers.

## How it was found

_not recorded_

## Prevention

Cover grant retry in `services/authentication_service/src/domain/microsoft/test.rs` and mailbox discovery in `crates/email/src/outbound/mailbox_pg/test/reauthorization.rs`.

## Prior art

None found.
