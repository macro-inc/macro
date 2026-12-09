---
pr: 9599
title: "fix(email): recover attachments whose upload never finished"
date: 2026-11-05
area: "email"
crates:
  - "documents"
  - "email"
  - "email_db_client"
paths:
  - ".sqlx/query-1b81042c78e1ed0307bcea8735f699c3e4908ae7533f74144f27a5bcd0c4e5f6.json"
  - ".sqlx/query-b3bb26f4b163d8bea13a5a3fb0ea3d89543ceaefae74f8962e4504196d0b76c2.json"
  - "crates/documents/src/domain/service.rs"
  - "crates/documents/src/domain/service/tests.rs"
  - "crates/documents/src/outbound/pg_document_repo/tests.rs"
  - "crates/email/AGENTS.md"
  - "crates/email/src/domain/attachment_access.rs"
  - "crates/email/src/domain/attachment_access/test.rs"
  - "crates/email/src/outbound/email_pg_repo/attachment_access.rs"
  - "crates/email_db_client/fixtures/get_document_by_att_id.sql"
  - "crates/email_db_client/src/attachments/provider.rs"
  - "crates/email_db_client/src/attachments/provider/test.rs"
severity: user-facing
source: enriched
---

# fix(email): recover attachments whose upload never finished

[#9599](https://github.com/macro-inc/macro/pull/9599), merged 2026-11-05.

## Symptom

An email attachment could repeatedly fail to open with Document location is not ready as a presigned URL.

## Root cause

Import linked the attachment to a document before upload finished. Later read and import paths treated the link as proof of upload completion.

## Fix

In `attachment_access.rs`, retry through the provider when opening a linked document that is still awaiting its upload. In `documents/src/domain/service.rs`, let an import with matching bytes request an upload for the reused pending document.

## How it was found

_not recorded_

## Prevention

The email attachment access tests cover reopening an attachment with a pending document.

## Prior art

None found.
