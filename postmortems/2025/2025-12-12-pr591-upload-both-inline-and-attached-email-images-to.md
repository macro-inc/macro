---
pr: 591
title: "fix(email-service): Upload both inline and attached email images to sfs"
date: 2025-12-12
area: "email-service"
crates: []
paths:
  - "rust/cloud-storage/email_db_client/fixtures/fetch_new_email_media.sql"
  - "rust/cloud-storage/email_db_client/fixtures/fetch_thread_media_for_backfill.sql"
  - "rust/cloud-storage/email_db_client/src/attachments/provider/upload.rs"
  - "rust/cloud-storage/email_db_client/src/attachments/provider/upload/test.rs"
  - "rust/cloud-storage/email_db_client/src/attachments/provider/upload_filters.rs"
severity: user-facing
source: enriched
---

# fix(email-service): Upload both inline and attached email images to sfs

[#591](https://github.com/macro-inc/macro/pull/591), merged 2025-12-12.

## Symptom

Inline email images were omitted from static file storage when ingesting new mail or backfilling a thread.

## Root cause

The shared media filter in `rust/cloud-storage/email_db_client/src/attachments/provider/upload_filters.rs` required image attachments to have a null `content_id`. That condition excluded inline images.

## Fix

Remove the null check from `ATTACHMENT_MIME_TYPE_FILTERS_WITH_MEDIA`. The backfill and new-mail queries now select both inline and attached images along with videos.

## How it was found

_not recorded_

## Prevention

Update the fixtures and assertions in `rust/cloud-storage/email_db_client/src/attachments/provider/upload/test.rs` and the corresponding SQL fixture files to expect inline images in both query results.

## Prior art

None found.
