---
pr: 353
title: "fix(infra): pulumi deleting tags accidentally"
date: 2025-11-27
area: "infra"
crates: []
paths:
  - "infra/bun.lock"
  - "infra/fusion-auth/resources/ecr.ts"
  - "infra/package.json"
  - "infra/packages/lambda/src/worker_trigger_lambda.ts"
  - "infra/packages/resources/src/resources/bucket.ts"
  - "infra/packages/service/src/ecr.ts"
  - "infra/packages/service/src/ecr_v2.ts"
  - "infra/stacks/authentication-service/user-link-cleanup-lambda.ts"
  - "infra/stacks/cloud-storage-cache/index.ts"
  - "infra/stacks/cloud-storage-service/delete-chat-handler.ts"
  - "infra/stacks/cloud-storage-service/docx-unzip-handler-lambda.ts"
  - "infra/stacks/deleted-item-poller/lambda.ts"
  - "infra/stacks/dlp-handler/dlp-handler.ts"
  - "infra/stacks/document-storage/replication-bucket.ts"
  - "infra/stacks/document-text-extractor/document-text-extractor.ts"
  - "infra/stacks/email-service/refresh_lambda.ts"
  - "infra/stacks/email-service/scheduled_lambda.ts"
  - "infra/stacks/email-suppression/email-suppression.ts"
  - "infra/stacks/notification-email-poller/notification-email-poller.ts"
  - "infra/stacks/organization-retention/organization-retention-handler.ts"
  - "infra/stacks/organization-retention/organization-retention-trigger.ts"
  - "infra/stacks/search-upload/search-upload-lambda.ts"
  - "infra/stacks/sha-ref-count-resetter/sha-ref-count-resetter-worker.ts"
severity: internal
source: backfilled
---

# fix(infra): pulumi deleting tags accidentally

[#353](https://github.com/macro-inc/macro/pull/353), merged 2025-11-27.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

This PR fixes pulumi image builder accidentally deleting tags if the sha that is being uploaded is the same as the previous tag.

The fix was to bump pulumi package version.

I also add in a more sensible lifecycle in the ECR repository where we only delete untagged images that are > 1 day old

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
