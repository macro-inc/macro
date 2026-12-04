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
source: backfilled
---

# fix(email-service): Upload both inline and attached email images to sfs

[#591](https://github.com/macro-inc/macro/pull/591), merged 2025-12-12.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Previously we were only uploading attached and not inline email images to SFS. We actually want to upload inline email images as well.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
