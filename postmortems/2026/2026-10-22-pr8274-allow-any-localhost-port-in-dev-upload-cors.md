---
pr: 8274
title: "fix(infra): allow any localhost port in dev upload CORS"
date: 2026-10-22
area: "infra"
crates: []
paths:
  - "infra/packages/resources/src/resources/cors.test.ts"
  - "infra/packages/resources/src/resources/cors.ts"
  - "infra/stacks/bulk-upload/upload-bucket.test.ts"
severity: internal
source: backfilled
---

# fix(infra): allow any localhost port in dev upload CORS

[#8274](https://github.com/macro-inc/macro/pull/8274), merged 2026-10-22.

## Symptom

_not recorded_

## Root cause

Hosted-dev uploads go straight from the browser to presigned S3 URLs, so the bucket CORS allowlist applies even when the API is proxied through Vite's `/__macro_dev/`. The shared allowlist only had `localhost:3000`–`3009`, so a frontend on any other port fails uploads. Preflights against the current dev buckets:

| Origin | `doc-storage-dev`, `static-file-storage-dev`, `bulk-upload-staging-dev`, `docx-upload-dev` |
| --- | --- |
| `http://localhost:3000` | 200 |
| `http://localhost:3104` | 403 |

This replaces the docs-only note in #8272. Teo asked for a wider allowlist instead.

## Fix

- `infra/packages/resources/src/resources/cors.ts` imports `stack` from `infra/packages/shared`, as `bucket.ts` does. On non-prod stacks, `ALLOWED_ORIGINS` has `http://localhost:*` and `https://localhost:*` in place of the 20 fixed-port entries. The other origins are shared by every stack and unchanged.
- **Callers are unchanged.** `createBucket`, `createBucketV2`, and the static file bucket already use `ALLOWED_ORIGINS`. Together they cover every bucket with a CORS rule:
  - `doc-storage`
  - `static-file-storage`
  - `bulk-upload-staging`
  - `docx-upload`
  - `macro-github-pull-request-patches`
  - email attachments
  - `macro-call-recording`
  - `macro-agent-session-changes`
- **The wildcard matches ports.** S3 allows one `*` per `AllowedOrigin`, and it matches any substring, colons and digits included, anchored at both ends. Preflights against the existing `https://*.preview.macro.com` rule on `doc-storage-dev` show this:
  - `https://localhost:3104.preview.macro.com` returns 200.
  - `https://x:9.preview.macro.com` returns 200.
  - `https://foo.preview.macro.com.evil.com` returns 403.
- **Prod is unchanged.** On prod, `ALLOWED_ORIGINS` is the same 38 origins as `main`, in the same order, so the prod CORS resources diff to nothing. `cors.test.ts` mocks the shared stack per stage and loads `cors.ts` once for each.
- `127.0.0.1` is not added, because it was never allowed in any stage.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `infra/packages/resources/src/resources/cors.test.ts`
- `infra/stacks/bulk-upload/upload-bucket.test.ts`

## Prior art

_not recorded_
