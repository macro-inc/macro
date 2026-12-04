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
source: backfilled
---

# fix(documents): show trashed documents as deleted to non-owners

[#11272](https://github.com/macro-inc/macro/pull/11272), merged 2026-11-18.

## Symptom

_not recorded_

## Root cause

A message attaching a document its owner had moved to the trash still showed the document's real name in its chip. A channel member who was not the owner could click it, and the document then said "You don't have access to this file", which reads as a permissions problem rather than a deleted file. The channel's Attachments tab lists the same chip.

Soup leaves trashed documents out, so the chip's preview falls back to `POST /documents/preview`, and that query looked documents up by id without checking `deletedAt`: every trashed document previewed as `access` with its name.

## Fix

- `batch_get_document_preview_v2` takes the acting user's id and keeps a trashed document only for its owner, the one person who can still open it (the same owner-only rule `entity_access` applies to deleted documents). For anyone else, or for a caller with no user, it answers `DoesNotExist`, so the chip shows the existing Deleted state that a permanently deleted document already shows: not clickable, no name. This follows how an attachment to a deleted project reads as unavailable.
- The DSS handler passes `acting_user` from its optional authorization; the span skips the id.
- The Attachments tab's chip row now sizes a Deleted, No Access, or Loading chip to its content. Those states render a block-level element, which stretched across the whole row.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
