---
pr: 2953
title: "fix(infra): manage createBucket CORS via BucketCorsConfigurationV2"
date: 2026-04-29
area: "infra"
crates: []
paths:
  - "infra/packages/resources/src/resources/bucket.ts"
severity: internal
source: backfilled
---

# fix(infra): manage createBucket CORS via BucketCorsConfigurationV2

[#2953](https://github.com/macro-inc/macro/pull/2953), merged 2026-04-29.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

`createBucket` was setting CORS via the deprecated `corsRules` field on `aws.s3.Bucket`. The underlying TF provider silently no-ops on changes to that field — Pulumi reports `~ updated` but the S3 bucket keeps its old `AllowedOrigins` (verified on `macro-call-recording-dev`: only `localhost:3000`, missing `:3001-3009` and `*.preview.macro.com` despite multiple `cors.ts` updates).

Move CORS to a separate `BucketCorsConfigurationV2` resource (same pattern `createBucketV2` already uses) so `ALLOWED_ORIGINS` changes actually propagate on the next `pulumi up`. All stacks that use `createBucket` (dss, call-recording, etc.) need to be re-applied to pick this up.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
