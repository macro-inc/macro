---
pr: 2953
title: "fix(infra): manage createBucket CORS via BucketCorsConfigurationV2"
date: 2026-04-29
area: "infra"
crates: []
paths:
  - "infra/packages/resources/src/resources/bucket.ts"
severity: internal
source: enriched
---

# fix(infra): manage createBucket CORS via BucketCorsConfigurationV2

[#2953](https://github.com/macro-inc/macro/pull/2953), merged 2026-04-29.

## Symptom

Pulumi reported updating bucket CORS, but the S3 bucket retained its old allowed origins.

## Root cause

`createBucket` used the deprecated inline `corsRules` field on `aws.s3.Bucket`, whose updates were ignored by the provider.

## Fix

Create a dependent `BucketCorsConfigurationV2` resource in `infra/packages/resources/src/resources/bucket.ts`. Manage `ALLOWED_ORIGINS` and the existing CORS settings through that resource.

## How it was found

The PR body records checking the deployed bucket's `AllowedOrigins` after CORS changes.

## Prevention

No new regression test added.

## Prior art

None found.
