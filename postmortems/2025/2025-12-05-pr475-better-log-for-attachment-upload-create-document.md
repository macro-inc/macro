---
pr: 475
title: "fix(email-service): Better log for attachment upload create document failure"
date: 2025-12-05
area: "email-service"
crates: []
paths:
  - "rust/cloud-storage/email_service/src/util/upload_attachment.rs"
severity: user-facing
source: enriched
---

# fix(email-service): Better log for attachment upload create document failure

[#475](https://github.com/macro-inc/macro/pull/475), merged 2025-12-05.

## Symptom

Attachment uploads that failed to create a document record surfaced a generic error message.

## Root cause

The call in `upload_attachment.rs` supplied static context whose displayed message omitted the underlying error.

## Fix

Replace the static context in `upload_attachment.rs` with an error message that includes the original error. This exposes the reason for the document-record creation failure in the attachment upload log.

## How it was found

The PR body records that more detail was needed while debugging a document-record creation failure.

## Prevention

No new regression test added.

## Prior art

None found.
