---
pr: 12200
title: "fix(email): download email attachments in the desktop and mobile apps"
date: 2026-12-02
area: "email"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/email-message/attachment-action-adapter.test.ts"
  - "apps/web/src/features/email-message/attachment-action-adapter.ts"
  - "apps/web/src/features/next-soup/actions/make-download-action.ts"
  - "apps/web/src/features/ui-gallery/toast-inventory.tsx"
  - "apps/web/src/lib/core/component/FileDownload/browser-test/download.browser.e2e.ts"
  - "apps/web/src/lib/core/component/FileDownload/browser-test/main.tsx"
  - "apps/web/src/lib/core/util/createFileDownload.test.ts"
  - "apps/web/src/lib/core/util/createFileDownload.ts"
  - "apps/web/src/lib/queries/email/attachment-download.test.ts"
  - "apps/web/src/lib/queries/email/attachment-download.ts"
  - "apps/web/tests/email-e2e/ledger/manifest/thread.ts"
  - "apps/web/tests/email-e2e/ledger/proofs.tsv"
  - "apps/web/tests/email-e2e/states-thread-attachments.spec.ts"
  - "docs/agent-guide/files.md"
  - "infra/stacks/email-service/AGENTS.md"
  - "infra/stacks/email-service/index.ts"
  - "infra/stacks/email-service/s3-cloudfront-distribution.ts"
severity: user-facing
source: backfilled
---

# fix(email): download email attachments in the desktop and mobile apps

[#12200](https://github.com/macro-inc/macro/pull/12200), merged 2026-12-02.

## Symptom

_not recorded_

## Root cause

Email attachment downloads failed in every native app (desktop, iOS, Android) and worked on the web. Prod traces for `email.download_attachment` over 29 days: web 232 ok / 0 errors; desktop 0 / 10; iOS 0 / 21; Android 0 / 5.

The chip asks the email service for a signed URL on the attachments CloudFront distribution. Unlike `link-sharing` (`location[-dev].macro.com`), the email attachments distribution had no `*.macro.com` alias and used its raw `*.cloudfront.net` domain. In Tauri, `platformFetch` sends external hosts through `tauri-plugin-http`, whose capability scope allows `https://*.macro.com` and the S3 buckets, not `*.cloudfront.net`, so every native attachment fetch was refused locally before being sent.

In addition, `downloadEmailAttachment` called `downloadFile` directly instead of `createFileDownload`, bypassing iOS native file export / Web Share handling.

Task: https://macro.com/app/task/01a21355-c0eb-7960-9f5f-de9564b862cc

## Fix

```
chip ─▶ GET /email/attachments/{id} ─▶ signed URL on email-attachments[-dev].macro.com
     ─▶ fetchPresignedBlobWithProgress (platformFetch)
          ├─ native apps: tauri-plugin-http (allowed by existing https://*.macro.com scope)
          └─ web: browser fetch (CloudFront ResponseHeadersPolicy answers ACAO: *)
     ─▶ startFileDownload (createFileDownload) ─▶ browser download / native iOS & Android save
```

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/email-message/attachment-action-adapter.test.ts`
- `apps/web/src/lib/core/component/FileDownload/browser-test/download.browser.e2e.ts`
- `apps/web/src/lib/core/component/FileDownload/browser-test/main.tsx`
- `apps/web/src/lib/core/util/createFileDownload.test.ts`
- `apps/web/src/lib/queries/email/attachment-download.test.ts`
- `apps/web/tests/email-e2e/ledger/manifest/thread.ts`
- `apps/web/tests/email-e2e/ledger/proofs.tsv`
- `apps/web/tests/email-e2e/states-thread-attachments.spec.ts`

## Prior art

_not recorded_
