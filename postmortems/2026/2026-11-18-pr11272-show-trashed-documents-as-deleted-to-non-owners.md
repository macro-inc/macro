---
pr: 11272
title: "fix(documents): show trashed documents as deleted to non-owners"
date: 2026-11-18
area: "documents"
crates:
  - "document_storage_service"
  - "macro_db_client"
  - "web"
paths:
  - ".sqlx/query-61476d62bb45b5b8940a971f94953eaf35886831c2f5cb934f0c092f678509be.json"
  - "apps/web/src/features/channel/Attachments/AttachmentChipRow.tsx"
  - "crates/macro_db_client/fixtures/document_preview.sql"
  - "crates/macro_db_client/src/document/preview.rs"
  - "crates/macro_db_client/src/document/preview/test.rs"
  - "services/document_storage_service/src/api/documents/get_batch_preview.rs"
severity: user-facing
source: enriched
---

# fix(documents): show trashed documents as deleted to non-owners

[#11272](https://github.com/macro-inc/macro/pull/11272), merged 2026-11-18.

## Symptom

A channel attachment chip could show the name of a trashed document to a non-owner, then open to an access error.

## Root cause

The fallback document preview query selected trashed documents without applying the owner-only rule for opening them.

## Fix

`crates/macro_db_client/src/document/preview.rs` scopes trashed previews to the recorded owner. Other viewers receive the deleted preview, and `AttachmentChipRow.tsx` sizes the rendered chip to its content.

## How it was found

_not recorded_

## Prevention

`crates/macro_db_client/src/document/preview/test.rs` and `fixtures/document_preview.sql` cover the trashed case for owners and other viewers.

## Prior art

None found.
