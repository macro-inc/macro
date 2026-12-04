---
pr: 7639
title: "fix(infra): allow https://localhost dev origins in S3 CORS"
date: 2026-10-06
area: "infra"
crates: []
paths:
  - "infra/packages/resources/src/resources/cors.ts"
  - "infra/stacks/bulk-upload/upload-bucket.test.ts"
severity: internal
source: backfilled
---

# fix(infra): allow https://localhost dev origins in S3 CORS

[#7639](https://github.com/macro-inc/macro/pull/7639), merged 2026-10-06.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Image uploads fail from the HTTPS Vite dev server (`https://localhost:300x`). The static file service hands back a presigned S3 URL, and the browser PUTs to it directly (`staticFileClient.uploadToPresignedUrl`). The bucket's CORS rule only allowed `http://localhost:3000-3009`, so the preflight was rejected once local dev moved to HTTPS (#6429).

This adds `https://localhost:3000-3009` to the shared `ALLOWED_ORIGINS` in `infra/packages/resources/src/resources/cors.ts`. That list feeds the static-file bucket's CORS rules and the buckets created by `createBucket` / `createBucketV2`.

## How it was found

_not recorded_

## Prevention

- `bun test infra/stacks/bulk-upload/upload-bucket.test.ts` passes, with a new assertion that `https://localhost:3000` is an allowed origin.
- Biome check is clean on the changed files.


<div><a href="https://cursor.com/agents/bc-5c8c1cca-aa14-47f7-b6c1-c707c29e6763?cursor_ref=pr_footer&cursor_cta=open_in_web"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-web-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-web-light.png"></picture></a>&nbsp;<a href="https://cursor.com/background-agent?bcId=bc-5c8c1cca-aa14-47f7-b6c1-c707c29e6763&cursor_ref=pr_footer&cursor_cta=open_in_cursor"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-cursor-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-cursor-light.png"></picture></a>&nbsp;</div>

## Prior art

_not recorded_
