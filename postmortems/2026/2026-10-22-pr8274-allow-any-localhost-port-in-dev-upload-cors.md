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
source: enriched
---

# fix(infra): allow any localhost port in dev upload CORS

[#8274](https://github.com/macro-inc/macro/pull/8274), merged 2026-10-22.

## Symptom

Direct uploads from a local frontend outside ports 3000–3009 failed against hosted dev.

## Root cause

The shared S3 CORS allowlist only covered those fixed localhost ports, and uploads went directly to presigned bucket URLs.

## Fix

Use localhost wildcard ports for non-production stacks in `cors.ts`. Keep the production port list fixed.

## How it was found

The PR body records dev bucket preflights passing on port 3000 and returning 403 on port 3104.

## Prevention

`cors.test.ts` and `upload-bucket.test.ts` check environment-specific origins and the S3 wildcard constraint.

## Prior art

- [#7639](https://github.com/macro-inc/macro/pull/7639): expanded the earlier localhost upload CORS rules to HTTPS.
