---
pr: 15015
title: "fix(email): retry pending attachment uploads during backfill"
date: 2026-12-20
area: "email"
crates:
  - "email"
  - "email_db_client"
paths:
  - ".sqlx/query-ec586ecffaa335f29a7b5197ffbc14cd85f207e123634267bc578f0ac54f5f59.json"
  - "crates/email/email/core/src/backfill_jobs/worker/attachment.rs"
  - "crates/email/email/core/src/backfill_jobs/worker/ports.rs"
  - "crates/email/email_db_client/fixtures/get_document_by_att_id.sql"
  - "crates/email/email_db_client/src/attachments/provider.rs"
  - "crates/email/email_db_client/src/attachments/provider/test.rs"
  - "crates/email/email_db_client/src/attachments/provider/upload.rs"
severity: user-facing
source: written
---

# fix(email): retry pending attachment uploads during backfill

[#15015](https://github.com/macro-inc/macro/pull/15015).

## Symptom

An interrupted attachment upload left a document without content even after backfill ran again.

## Root cause

Document storage commits the attachment link before the worker uploads the bytes.
Both the final mailbox pass and the worker treated any live link as a completed upload.

## Fix

Retry a linked document only when it is still pending and the upload flag is false.
Storage can reissue an upload for that document when the checksum matches.
DOCX conversion and spreadsheets do not use this retry path.

## How it was found

Tracing the write order revealed the gap. A database test reproduced the skip with a linked, pending PDF.

## Prevention

`backfill_retries_pending_document_uploads` checks that both stages retry a pending PDF
and skip uploaded, ready, failed, DOCX and spreadsheet documents.

## Prior art

- [#9599](https://github.com/macro-inc/macro/pull/9599) added recovery on open and checksum-checked reuse of a pending document.
- [#9039](https://github.com/macro-inc/macro/pull/9039) moved the worker’s skip check into mailbox selection too, so both checks must agree.
- [#3244](https://github.com/macro-inc/macro/pull/3244) marked historical content ready even when the upload flag was stale.
