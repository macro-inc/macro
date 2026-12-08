---
pr: 11381
title: "fix(email): store mail with NUL characters instead of retrying it"
date: 2026-11-19
area: "email"
crates:
  - "email"
  - "email_db_client"
  - "email_service"
paths:
  - "crates/email/AGENTS.md"
  - "crates/email/src/domain/mailbox.rs"
  - "crates/email/src/domain/mailbox/telemetry.rs"
  - "crates/email/src/outbound/mailbox_pg.rs"
  - "crates/email/src/outbound/mailbox_pg/ingest.rs"
  - "crates/email/src/outbound/mailbox_pg/progress/test.rs"
  - "crates/email/src/outbound/mailbox_pg/test.rs"
  - "crates/email/src/outbound/mailbox_pg/test/retries.rs"
  - "crates/email/src/outbound/mailbox_pg/test/unstorable_values.rs"
  - "crates/email_db_client/AGENTS.md"
  - "crates/email_db_client/src/parse/mod.rs"
  - "crates/email_db_client/src/parse/nul_characters.rs"
  - "crates/email_db_client/src/parse/service_to_db.rs"
  - "crates/email_db_client/src/threads/insert/test.rs"
  - "docs/runbooks/outlook-sync.md"
  - "services/email_service/src/outbound/mailbox_projection.rs"
severity: user-facing
source: enriched
---

# fix(email): store mail with NUL characters instead of retrying it

[#11381](https://github.com/macro-inc/macro/pull/11381), merged 2026-11-19.

## Symptom

Mail containing NUL characters could fail to import on every attempt and delay folder completion.

## Root cause

The Gmail and Outlook ingest paths passed NUL-containing text and JSON to PostgreSQL, which rejects it. Outlook classified the resulting storage errors as unavailable persistence.

## Fix

Strip NUL characters in the provider ingest paths using `email_db_client/src/parse/nul_characters.rs`. Classify permanently rejected values as `Unstorable` in `email/src/domain/mailbox.rs` and bound their retries.

## How it was found

Database logs reported invalid UTF-8 byte sequence errors and Outlook repeatedly deferred the affected messages.

## Prevention

`mailbox_pg/test/unstorable_values.rs`, `mailbox_pg/test/retries.rs`, and `email_db_client/src/threads/insert/test.rs` cover value cleanup and retry treatment.

## Prior art

- [#10107](https://github.com/macro-inc/macro/pull/10107): Added the abandonment policy for Outlook messages that cannot reconcile.
