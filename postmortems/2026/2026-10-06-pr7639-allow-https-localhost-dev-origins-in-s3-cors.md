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
source: enriched
---

# fix(infra): allow https://localhost dev origins in S3 CORS

[#7639](https://github.com/macro-inc/macro/pull/7639), merged 2026-10-06.

## Symptom

Direct image uploads failed from the HTTPS localhost development site.

## Root cause

The S3 CORS rule used shared `ALLOWED_ORIGINS` entries for HTTP localhost only, so the browser preflight for the HTTPS origin failed.

## Fix

Add the HTTPS localhost development ports to `infra/packages/resources/src/resources/cors.ts`. The shared bucket configuration can then authorize the browser PUT.

## How it was found

_not recorded_

## Prevention

`infra/stacks/bulk-upload/upload-bucket.test.ts` asserts that the HTTPS localhost origin is allowed.

## Prior art

- [#6429](https://github.com/macro-inc/macro/pull/6429): Moved local development to HTTPS.
