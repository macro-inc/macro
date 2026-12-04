---
pr: 628
title: "fix(email-service): Attachment filetype guessing logic improvement"
date: 2025-12-15
area: "email-service"
crates: []
paths:
  - "rust/cloud-storage/email_db_client/src/parse/service_to_db.rs"
  - "rust/cloud-storage/email_service/src/util/upload_attachment.rs"
  - "rust/cloud-storage/gmail_client/src/parse/payload.rs"
severity: user-facing
source: backfilled
---

# fix(email-service): Attachment filetype guessing logic improvement

[#628](https://github.com/macro-inc/macro/pull/628), merged 2025-12-15.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

If `mime_guess` can't determine the file type of the file, fallback to using everything after the last `.` in the filename.

`application/ics` isn't supported by `mime_guess`, so calendar invites with that mime type were failing to download. fallback to using the `ics` in `invite.ics`. 

Also sometimes images have a .heic filename but a heif mime_type. heic is a subset of heif. In these cases, force the file type to be heic, so we don't upload the user's heic as an heif by guessing file type based on the mime_type.

Also store filename extensions as lowercase in the database. Will update existing ones later.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
