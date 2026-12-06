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
source: enriched
---

# fix(email): download email attachments in the desktop and mobile apps

[#12200](https://github.com/macro-inc/macro/pull/12200), merged 2026-12-02.

## Symptom

Email attachments failed to download on desktop, iOS, and Android.

## Root cause

The attachment CDN returned URLs outside the Tauri HTTP capability scope. `downloadEmailAttachment` also bypassed the shared native file export path.

## Fix

The attachment CDN gains hostnames covered by the existing native capability. `attachment-action-adapter.ts` passes `emailAttachmentDownloadSource` through `startFileDownload` to use the shared transport and native export handling.

## How it was found

Production traces showed successful web downloads and failures on every native platform sampled.

## Prevention

`apps/web/src/lib/queries/email/attachment-download.test.ts`, `src/lib/core/util/createFileDownload.test.ts`, and `apps/web/tests/email-e2e/states-thread-attachments.spec.ts` cover the download path.

## Prior art

None found.
