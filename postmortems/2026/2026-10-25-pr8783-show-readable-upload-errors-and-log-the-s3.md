---
pr: 8783
title: "fix(email): show readable upload errors and log the S3 rejection"
date: 2026-10-25
area: "email"
crates:
  - "web"
paths:
  - "apps/web/src/lib/queries/email/attachment.test.tsx"
  - "apps/web/src/lib/service-clients/service-storage/util/uploadToPresignedUrl.test.ts"
  - "apps/web/src/lib/service-clients/service-storage/util/uploadToPresignedUrl.ts"
severity: user-facing
source: backfilled
---

# fix(email): show readable upload errors and log the S3 rejection

[#8783](https://github.com/macro-inc/macro/pull/8783), merged 2026-10-25.

## Symptom

_not recorded_

## Root cause

When S3 rejects a presigned attachment upload, the composer shows the raw S3 error XML in its toasts. Gmail and Outlook drafts behave the same way. The XML was also the only record of why S3 refused. For a `SignatureDoesNotMatch` error, that body echoes the signature and the access key.

The Oct 24 QA uploads failed with `AccessDenied` and the message "because no VPC endpoint policy allows the s3:PutObject action". Datadog has 21 of these errors, all from one QA browser. Our infrastructure has no restrictive S3 endpoint policy, so the deny most likely comes from the QA machine's network. This PR does not change that 403.

## Fix

`uploadToPresignedUrl` turns any non-2xx response into the error `Upload failed`. It also emits one `storage_upload.rejected` warning with these fields:

- the HTTP status
- the S3 `Code`, `Message`, and `RequestId`
- the URL's age when the request was sent, and its `X-Amz-Expires`
- the first four characters of `X-Amz-Credential` (`ASIA` for role credentials, `AKIA` for static keys)

These fields tell an expired URL, a credential problem, and a policy deny apart. The response body, the signature, the session token, and the full access key never reach the log or the caller.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/queries/email/attachment.test.tsx`
- `apps/web/src/lib/service-clients/service-storage/util/uploadToPresignedUrl.test.ts`

## Prior art

_not recorded_
