---
pr: 11583
title: "fix(email): keep presigned upload credentials out of attachment errors"
date: 2026-11-20
area: "email"
crates:
  - "ai_tools"
  - "email"
  - "email_service"
  - "static_file_service_client"
paths:
  - "Cargo.lock"
  - "crates/ai_tools/src/email_attachments.rs"
  - "crates/email/AGENTS.md"
  - "crates/static_file_service_client/AGENTS.md"
  - "crates/static_file_service_client/src/put_file.rs"
  - "crates/static_file_service_client/src/put_file/test.rs"
  - "services/email_service/AGENTS.md"
  - "services/email_service/Cargo.toml"
  - "services/email_service/src/bin/backfill_gmail_attachments/upload.rs"
  - "services/email_service/src/outbound/mailbox_projection.rs"
  - "services/email_service/src/outbound/mailbox_projection/test.rs"
  - "services/email_service/src/util/upload_attachment.rs"
  - "services/email_service/src/util/upload_attachment/test.rs"
severity: user-facing
source: backfilled
---

# fix(email): keep presigned upload credentials out of attachment errors

[#11583](https://github.com/macro-inc/macro/pull/11583), merged 2026-11-20.

## Symptom

_not recorded_

## Root cause

A reqwest error prints its request URL, and a presigned S3 URL's query holds the signer's access key id, a temporary session token and the signature. When storing an email attachment failed, the logged error carried that whole URL: the static file client passed reqwest errors up unchanged, and the DSS presigned upload kept both the error text and S3's full response body, which on a bad signature echoes the signed request, query string included. Anyone who can read the worker's logs could reuse the session token until it expired.

Separately, when an Outlook attachment download failed, the projection's deferral named no attachment (`outlook.attachment_id` was set only for failed uploads), so a download that kept failing could not be identified until it was abandoned.

## Fix

- **Static file client** (`crates/static_file_service_client/src/put_file.rs`): every reqwest error leaves the client with `without_url()`: the reserve request, the presigned PUT and the remote-file fetch. This covers attachment uploads, signature images and contact photos, and every other service that uploads through this client.
- **DSS presigned upload** (`services/email_service/src/util/upload_attachment.rs`): `PresignedUrlUploadFailed(StatusCode, String)` becomes `PresignedUrlUnreachable(reqwest::Error)`, URL stripped, for a request that got no answer, and `PresignedUrlRefused { status, code }` for a refusal, which keeps only S3's error `<Code>` (`SignatureDoesNotMatch`, `AccessDenied`, `SlowDown`, ...) parsed from the body with `nom`. The rest of the body is never read into the error. The transport failure no longer pretends to be a 500.
- **Gmail attachment backfill binary** (`src/bin/backfill_gmail_attachments/upload.rs`): the same two fixes on its own presigned upload, reusing `s3_error_code`.
- **`SendEmail` attachments** (`crates/ai_tools/src/email_attachments.rs`): a failed download of the document being attached put the reqwest error, presigned URL included, into the `AttachmentUnavailable` reason, which reaches the model and the user. The download moves into `download`, which strips the URL from both the send and the body-read errors.
- **Outlook projection** (`services/email_service/src/outbound/mailbox_projection.rs`): when the attachment step returns a failure that is not an upload effect (a failed download or database step), it records `outlook.attachment_id` on the projection span. The domain still records it for upload effects, so the span carries the field once either way.
- Guidance for the static file client, email_service and the email crate.

Downloads needed no change: the Graph transport maps request failures to fixed messages, the Outlook body read fails with fixed text, and `gmail_client` already strips URLs.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
