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
source: enriched
---

# fix(email-service): Attachment filetype guessing logic improvement

[#628](https://github.com/macro-inc/macro/pull/628), merged 2025-12-15.

## Symptom

Some calendar invitation attachments failed to download. HEIC files declared as HEIF could be uploaded with the wrong extension.

## Root cause

The upload helper in `rust/cloud-storage/email_service/src/util/upload_attachment.rs` depended on the first MIME-derived extension, and `mime_guess` did not recognize `application/ics`.

## Fix

Fall back to the last filename extension and keep HEIC when the filename identifies it. Normalize stored extensions to lowercase in `rust/cloud-storage/email_db_client/src/parse/service_to_db.rs`.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#609](https://github.com/macro-inc/macro/pull/609): handled missing filenames in the same attachment upload path.
