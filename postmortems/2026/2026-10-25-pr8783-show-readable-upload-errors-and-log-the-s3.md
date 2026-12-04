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
source: enriched
---

# fix(email): show readable upload errors and log the S3 rejection

[#8783](https://github.com/macro-inc/macro/pull/8783), merged 2026-10-25.

## Symptom

A rejected attachment upload displayed raw storage error XML in the email toast, potentially including credential material echoed in the response.

## Root cause

The presigned upload helper returned the storage response body as the caller's message.

## Fix

Return a generic upload failure from `uploadToPresignedUrl.ts` for fetch and XHR. Emit a structured warning with a limited set of rejection diagnostics and omit the raw response and credentials.

## How it was found

QA attachment upload failures were observed in browser telemetry as storage access denials.

## Prevention

Add tests in `lib/service-clients/service-storage/util/uploadToPresignedUrl.test.ts` and `lib/queries/email/attachment.test.tsx`.

## Prior art

None found.
