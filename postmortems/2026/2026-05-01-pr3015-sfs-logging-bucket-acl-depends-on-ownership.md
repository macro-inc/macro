---
pr: 3015
title: "fix: sfs logging bucket ACL depends on ownership controls"
date: 2026-05-01
area: "repo"
crates: []
paths:
  - "infra/stacks/static-file-service/distribution.ts"
severity: internal
source: enriched
---

# fix: sfs logging bucket ACL depends on ownership controls

[#3015](https://github.com/macro-inc/macro/pull/3015), merged 2026-05-01.

## Symptom

The production static-file deployment failed with `AccessControlListNotSupported` when applying the log bucket ACL.

## Root cause

Pulumi could apply `BucketAclV2` in parallel with the bucket ownership controls on which it depended.

## Fix

Retain the ownership resource as `logBucketOwnership` in `distribution.ts` and declare it as a dependency of the ACL. The deployment now applies ownership controls first.

## How it was found

The production deployment returned the S3 ACL error.

## Prevention

No new regression test added.

## Prior art

- [#3007](https://github.com/macro-inc/macro/pull/3007): It introduced the access log bucket and its ACL.
