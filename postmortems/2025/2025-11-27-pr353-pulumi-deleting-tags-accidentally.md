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
source: enriched
---

# fix(infra): pulumi deleting tags accidentally

[#353](https://github.com/macro-inc/macro/pull/353), merged 2025-11-27.

## Symptom

Publishing an image with the same digest as the previous tagged image could delete its registry tags.

## Root cause

The Pulumi image builder mishandled tag updates when the digest being uploaded matched the previous one.

## Fix

The infrastructure dependency update in `infra/bun.lock` upgrades the Pulumi image builder. The ECR lifecycle policy is scoped to untagged images older than one day.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#346](https://github.com/macro-inc/macro/pull/346): changed automatic ECR lifecycle policy creation, which this fix revisits when defining image retention.
