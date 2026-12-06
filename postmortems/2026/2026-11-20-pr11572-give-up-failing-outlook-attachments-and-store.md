---
pr: 11572
title: "fix(email): give up failing Outlook attachments and store empty files"
date: 2026-11-20
area: "email"
crates:
  - "email"
  - "email_db_client"
  - "email_service"
  - "macro_db_client"
  - "static_file_service_client"
paths:
  - ".sqlx/query-392652b1400e4d8b09aa1594455991349e0e32a3cbc682afd9ac588abe892b16.json"
  - ".sqlx/query-a2e5d5e1186fd1633f0db642caf59ebcb06123d17f432dece6c9ee7c74a61e3d.json"
  - ".sqlx/query-ea7bcb969b876193052b90b197e65db42dad762eed8166ff8a0ca34bbf889305.json"
  - ".sqlx/query-ee571fa88cec09a49d164eb189df78d41a0c845ca482df0b8cd0d1d7d9904d27.json"
  - ".sqlx/query-f9b4e9348a8a943f7af5f313d55d6367581d819b652ca531695d0f9a0dc24979.json"
  - "Cargo.lock"
  - "crates/email/AGENTS.md"
  - "crates/email/src/domain/mailbox/projection.rs"
  - "crates/email/src/domain/mailbox/projection/test.rs"
  - "crates/email/src/outbound/mailbox_pg/test.rs"
  - "crates/email_db_client/AGENTS.md"
  - "crates/email_db_client/src/attachments/provider/upload.rs"
  - "crates/email_db_client/src/attachments/provider/upload/test.rs"
  - "crates/macro_db_client/migrations/20261120051538_email_attachment_upload_failures.down.sql"
  - "crates/macro_db_client/migrations/20261120051538_email_attachment_upload_failures.up.sql"
  - "crates/static_file_service_client/AGENTS.md"
  - "crates/static_file_service_client/Cargo.toml"
  - "crates/static_file_service_client/src/put_file.rs"
  - "crates/static_file_service_client/src/put_file/test.rs"
  - "docs/runbooks/outlook-sync.md"
  - "services/email_service/Cargo.toml"
  - "services/email_service/src/outbound/inbox_lifecycle/inbox_sync/import_repository.rs"
  - "services/email_service/src/outbound/inbox_lifecycle/inbox_sync/integration_test.rs"
  - "services/email_service/src/outbound/mailbox_projection.rs"
  - "services/email_service/src/outbound/mailbox_projection/test.rs"
  - "services/email_service/src/util/upload_attachment.rs"
  - "services/email_service/src/util/upload_attachment/test.rs"
severity: user-facing
source: enriched
---

# fix(email): give up failing Outlook attachments and store empty files

[#11572](https://github.com/macro-inc/macro/pull/11572), merged 2026-11-20.

## Symptom

The Outlook attachment projection could keep retrying the same attachment and replaying other projection effects.

## Root cause

Empty attachment uploads omitted `Content-Length` and received 411. Interrupted Graph downloads could also fail repeatedly, and projection stored no per-attachment retry limit.

## Fix

Attachment upload clients send the explicit body length. `mailbox/projection.rs` classifies failures and limits retries per attachment, and the store records abandonment so projection can finish.

## How it was found

Provider and storage responses showed repeatable interrupted downloads and `411 Length Required` on empty uploads.

## Prevention

`crates/email/src/domain/mailbox/projection/test.rs` covers failure limits. `crates/email_db_client/src/attachments/provider/upload/test.rs` and `crates/static_file_service_client/src/put_file/test.rs` cover upload behavior.

## Prior art

None found.
