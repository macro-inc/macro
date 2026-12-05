---
pr: 435
title: "fix(iac): bulk upload lambda permissions"
date: 2025-12-03
area: "iac"
crates: []
paths:
  - "infra/stacks/bulk-upload/upload-extractor-lambda-handler.ts"
severity: internal
source: enriched
---

# fix(iac): bulk upload lambda permissions

[#435](https://github.com/macro-inc/macro/pull/435), merged 2025-12-03.

## Symptom

Pulumi showed the bulk-upload extractor role's permissions drifting out of sync.

## Root cause

`UploadExtractorLambdaHandler` managed policies through both the role's `managedPolicyArns` and a separate `RolePolicyAttachment` for the upload bucket.

## Fix

In `upload-extractor-lambda-handler.ts`, add the upload bucket policy to the role's managed policy list and declare dependencies on both policies. Remove the separate bucket attachment and the queue-specific Lambda invoke permission.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
