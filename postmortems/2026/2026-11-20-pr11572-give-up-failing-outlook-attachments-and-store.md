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
source: backfilled
---

# fix(email): give up failing Outlook attachments and store empty files

[#11572](https://github.com/macro-inc/macro/pull/11572), merged 2026-11-20.

## Symptom

_not recorded_

## Root cause

The Outlook mailbox projection retried a message's attachment step without limit (30 s per attempt, capped at ten minutes, never abandoned). Two attachment failures never stop failing, so they were retried forever:

- Graph returns some inline images with an empty body. reqwest sends an empty request body with no `Content-Length` header, and S3 refuses a presigned PUT without one, so the static file upload failed with `411 Length Required` on every try. The document upload to DSS's presigned URL had the same cause.
- Graph answers some attachment downloads with 200 and then cuts the body off, on every try, so the download failed as "Microsoft Graph attachment download was interrupted" each time.

Each retry also repeats the projection's other effects (the reindex event, view refresh and CRM jobs), so one stuck attachment costs far more than its own download.

## Fix

The 411 is fixed at its cause: uploads declare their length. On top of that, a failed attachment download or upload is counted on the attachment, and the email domain decides, the way `message_retry` does for message reads, whether the failure counts and when the attachment is given up. A given-up attachment keeps its upload claim, which every claim query already skips, so the projection finishes the event and later events never download it again.

```
download/upload fails
  -> attachment_failure_limit(error)
       None       throttling, tokens, reauth, lost lease, lock timeout   claim released, not counted
       Some(3)    permanent, forbidden, 404, unstorable                  failures + 1, then:
       Some(50)   anything else                                            below the limit: claim released
                                                                           at the limit: claim kept, upload_abandoned_at set,
                                                                           next attachment tried in the same pass
  each write: WHERE id = $1 AND upload_claimed_at = <the time the claiming statement returned>
```

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `services/email_service/src/outbound/inbox_lifecycle/inbox_sync/integration_test.rs`

## Prior art

_not recorded_
