---
pr: 11583
title: "fix(email): keep presigned upload credentials out of attachment errors"
date: 2026-11-20
area: "email"
crates:
  - "ai_tools"
  - "email"
  - "email_service"
  - "static_file_service_client"
paths:
  - "Cargo.lock"
  - "crates/ai_tools/src/email_attachments.rs"
  - "crates/email/AGENTS.md"
  - "crates/static_file_service_client/AGENTS.md"
  - "crates/static_file_service_client/src/put_file.rs"
  - "crates/static_file_service_client/src/put_file/test.rs"
  - "services/email_service/AGENTS.md"
  - "services/email_service/Cargo.toml"
  - "services/email_service/src/bin/backfill_gmail_attachments/upload.rs"
  - "services/email_service/src/outbound/mailbox_projection.rs"
  - "services/email_service/src/outbound/mailbox_projection/test.rs"
  - "services/email_service/src/util/upload_attachment.rs"
  - "services/email_service/src/util/upload_attachment/test.rs"
severity: user-facing
source: enriched
---

# fix(email): keep presigned upload credentials out of attachment errors

[#11583](https://github.com/macro-inc/macro/pull/11583), merged 2026-11-20.

## Symptom

Attachment upload failures could log presigned request credentials. Failed Outlook downloads could also defer projection without identifying the failed attachment.

## Root cause

The static file client propagated URL-bearing HTTP errors, and the DSS upload error retained a raw response body. The projection set its attachment identifier only after upload errors.

## Fix

`put_file.rs` strips URLs from request errors. `util/upload_attachment.rs` removes raw response text from presigned PUT failures, and the mailbox projection records the attachment ID for download deferrals.

## How it was found

_not recorded_

## Prevention

`crates/static_file_service_client/src/put_file/test.rs`, `services/email_service/src/util/upload_attachment/test.rs`, and `services/email_service/src/outbound/mailbox_projection/test.rs` update error and deferral coverage.

## Prior art

None found.
