---
pr: 358
title: "fix(iac): fix failing deploys"
date: 2025-11-28
area: "iac"
crates: []
paths:
  - "infra/packages/lambda/src/worker_trigger_lambda.ts"
  - "infra/stacks/cloud-storage-service/docx-unzip-bucket.ts"
  - "infra/stacks/link-sharing/file-storage-bucket.ts"
severity: internal
source: enriched
---

# fix(iac): fix failing deploys

[#358](https://github.com/macro-inc/macro/pull/358), merged 2025-11-28.

## Symptom

Deployment jobs, mainly for stacks with queues or buckets, failed after a Pulumi upgrade.

## Root cause

The upgraded Pulumi version expected resource state that differed from the existing stacks. The changed bucket policies lacked `s3:PutBucketNotification`, and `worker_trigger_lambda.ts` resolved the ZIP from the previous base path.

## Fix

`worker_trigger_lambda.ts` updates `HANDLER_BASE` to include `rust/cloud-storage` so the worker ZIP resolves under that workspace. `docx-unzip-bucket.ts` and `file-storage-bucket.ts` add `s3:PutBucketNotification` to the applicable S3 policies.

## How it was found

Deployment jobs began failing after the Pulumi version bump.

## Prevention

No new regression test added.

## Prior art

- [#353](https://github.com/macro-inc/macro/pull/353): The Pulumi upgrade for that fix preceded the stack state mismatch.
