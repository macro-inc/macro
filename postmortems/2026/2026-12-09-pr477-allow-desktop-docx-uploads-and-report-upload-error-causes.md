---
pr: 477
title: "fix(drive): allow desktop docx uploads and report upload error causes"
date: 2026-12-09
area: "drive"
crates:
  - "web"
paths:
  - "apps/web/src/lib/analytics/app-events.ts"
  - "apps/web/src/lib/core/util/platformFetch.test.ts"
  - "apps/web/src/lib/core/util/platformFetch.ts"
  - "apps/web/src/lib/core/util/result.ts"
  - "apps/web/src/lib/core/util/upload.test.ts"
  - "apps/web/src/lib/core/util/upload.ts"
  - "apps/web/src/lib/core/util/uploadFile.ts"
  - "apps/web/src/lib/service-clients/service-static-files/client.ts"
  - "apps/web/src/lib/service-clients/service-storage/util/upload-native.test.ts"
  - "apps/web/src/lib/service-clients/service-storage/util/upload.ts"
  - "apps/web/src/lib/service-clients/service-storage/util/uploadToPresignedUrl.test.ts"
  - "apps/web/src/lib/service-clients/service-storage/util/uploadToPresignedUrl.ts"
  - "apps/web/tauri/src-tauri/capabilities/desktop.json"
  - "postmortems/2026/2026-12-09-pr477-allow-desktop-docx-uploads-and-report-upload-error-causes.md"
severity: user-facing
source: written
---

# fix(drive): allow desktop docx uploads and report upload error causes

[#477](https://github.com/macro-inc/macro-internal/pull/477).

## Symptom

Uploading a `.docx` file from Drive in the desktop app failed within a second with a generic error toast, and analytics recorded `upload_error` with `type: UploadError` and `destination: dss` without the underlying cause.

## Root cause

`document_storage_service` signs `.docx` upload PUT URLs against `docx-upload-{dev,prod}.s3.us-east-1.amazonaws.com` (and folder zip uploads against `bulk-upload-staging-{dev,prod}.s3.us-east-1.amazonaws.com`). In the desktop app, files under 16 MB upload from JS through `uploadToPresignedUrl` and `@tauri-apps/plugin-http`, whose HTTP capability allowlist omitted those buckets. The plugin immediately rejected the PUT with a plain scope-denial string; `putFile` in `service-storage/util/upload.ts` rethrew without calling `deleteDocument`, `uploadToDSS` returned `dssUpload(...)` without `await` so its `catch` never ran for async rejections, and `uploadFile` wrapped the non-`Error` string into `UploadError`, losing the cause in both analytics and user-facing copy.

## Fix

Added `docx-upload-{dev,prod}` and `bulk-upload-staging-{dev,prod}` to `apps/web/tauri/src-tauri/capabilities/desktop.json` (keeping `default.json` untouched so mobile native hashes remain unchanged). Updated `service-storage/util/upload.ts` to always delete newly created DSS documents when a presigned PUT fails or throws and to propagate structured `ThrownResultError` / HTTP status details. Awaited `dssUpload` in `uploadToDSS`, classified failures into PII-free `reason` and optional `httpStatus` fields in `upload_error` analytics and telemetry logs, and rendered actionable failure messages in toasts.

## How it was found

Code inspection of the Drive upload path alongside live `.docx` upload reproduction against the dev backend, which surfaced the `docx-upload-dev.s3.us-east-1.amazonaws.com` PUT host and confirmed its omission from Tauri's HTTP capability scope.

## Prevention

Added regression tests in `upload.test.ts`, `upload-native.test.ts`, `uploadToPresignedUrl.test.ts`, and `platformFetch.test.ts` covering async DSS failure wrapping, PII-free analytics and telemetry fields, scope-denial classification, HTTP status propagation, and orphan document cleanup on thrown PUT failures.

## Prior art

- [#13142](https://github.com/macro-inc/macro/pull/13142): routed desktop uploads >= 16 MB through Rust while keeping smaller picked files on JS `platformFetch`.
- [#10572](https://github.com/macro-inc/macro/pull/10572): wrapped native transport outages as `TypeError` in `platformFetch` while intentionally leaving scope denials as plain strings.
- [#8783](https://github.com/macro-inc/macro/pull/8783): added allowlisted S3 rejection telemetry in `uploadToPresignedUrl` without leaking presigned credentials.
