---
pr: 791
title: "fix(email): keep a deleted attachment import from coming back"
date: 2026-12-10
area: "email"
crates:
  - "macro_db_client"
  - "email_db_client"
  - "email_service"
  - "apps/docs"
paths:
  - ".sqlx/query-ab247ffc14ba214561b1dbe6200ba83c6f9937823ba42cbbbe9e7e7778e403c5.json"
  - ".sqlx/query-de4f5a01fb6d9305b381f6a633d33f9110ae6c86d39666fb7bd51ca12395e8b1.json"
  - ".sqlx/query-f8eb13a2220c2e82362979a0ffd9d1f5f3a84dacca803076fd3d191928a44386.json"
  - "apps/docs/product/drive.mdx"
  - "crates/email/email_db_client/src/attachments/provider/upload.rs"
  - "crates/email/email_db_client/src/attachments/provider/upload/test.rs"
  - "crates/macro_db/macro_db_client/migrations/20261210210632_remember_deleted_email_attachment_imports.sql"
  - "crates/macro_db/macro_db_client/migrations/20261210214419_mark_deleted_email_attachment_imports.sql"
  - "crates/macro_db/macro_db_client/migrations/20261210220348_analyze_email_attachment_import_deleted_at.sql"
  - "crates/macro_db/macro_db_client/tests/deleted_email_attachment_imports.rs"
  - "services/email_service/src/bin/backfill_gmail_attachments/outbound.rs"
  - "services/email_service/src/outbound/mailbox_projection.rs"
  - "services/email_service/src/outbound/mailbox_projection/test.rs"
severity: user-facing
source: written
---

# fix(email): keep a deleted attachment import from coming back

[#791](https://github.com/macro-inc/macro-internal/pull/791).

## Symptom

In an Outlook mailbox, a document imported automatically from an email attachment came back about a minute after its owner deleted it for good: a new document, owned by the same person and linked to the same attachments, appeared after the message was moved to the Trash.

## Root cause

`MailboxEffects::attachments` in `mailbox_projection.rs` releases upload claims older than three minutes that have no `document_email` row and no stored file, to retry imports a terminated worker left behind. A finished import keeps its claim, and its `document_email` link was the only record that it finished. That link cascades away with its document, so a deleted import looked exactly like an abandoned claim: the next projection of the message released it and `new_email_document_atts` imported the attachment again.

## Fix

A statement-level trigger on `document_email` deletes sets `email_attachments.import_deleted_at` for each released link whose document is gone, covering every path that deletes a document for good. The column and the trigger are separate migrations, so no transaction holds locks on both tables, which an import takes in the opposite order, and a third samples the new column so the planner does not take the new filter for a 200-fold cut in rows. The stale-claim release, the claiming queries, the pending-upload check and the backfill selections all leave a marked attachment alone. Opening the attachment from its email still creates a document on demand.

## How it was found

A dev walk of the Files tab: deleting the walk's imported PDFs was followed by a new import of the same attachments once their thread was trashed. The attachments' claim times had been reset at the moment of the re-import, which only the projection's release allows.

## Prevention

`a_change_to_the_message_never_imports_a_deleted_document_again` drives the projection's attachment step after a finished import's document is deleted; it fails without the fix, downloading the attachment again. The trigger and query tests cover the permanent delete, the Trash, message deletion and the pending check.

## Prior art

- [#1350](https://github.com/macro-inc/macro/pull/1350) introduced upload claims; "not uploaded" has always been inferred from a missing `document_email` or `email_attachments_sfs` row.
- [#10948](https://github.com/macro-inc/macro/pull/10948) added the trigger on `document_email` deletes for links lost by cascades; this follows its probe-per-link pattern.
- [#10104](https://github.com/macro-inc/macro/pull/10104), [#11572](https://github.com/macro-inc/macro/pull/11572) and [#12843](https://github.com/macro-inc/macro/pull/12843) changed the projection's claim release and abandonment; a terminal per-attachment state (`upload_abandoned_at`) was the precedent for `import_deleted_at`.
- [#9599](https://github.com/macro-inc/macro/pull/9599) found a link is not proof an upload finished, so the new state records the deletion itself rather than the link.
