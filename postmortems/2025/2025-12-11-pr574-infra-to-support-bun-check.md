---
pr: 574
title: "fix(iac) : infra to support bun check"
date: 2025-12-11
area: "iac"
crates: []
paths:
  - ".github/workflows/code-check-infra.yml"
  - "infra/bun.lock"
  - "infra/fusion-auth/package.json"
  - "infra/fusion-auth/pnpm-lock.yaml"
  - "infra/fusion-auth/tsconfig.eslint.json"
  - "infra/fusion-auth/tsconfig.json"
  - "infra/networking/Pulumi.yaml"
  - "infra/networking/index.ts"
  - "infra/networking/package-lock.json"
  - "infra/networking/package.json"
  - "infra/package.json"
  - "infra/packages/lambda/src/lambda.ts"
  - "infra/packages/lambda/src/worker_trigger_lambda.ts"
  - "infra/packages/resources/src/index.ts"
  - "infra/packages/resources/src/resources/bucket.ts"
  - "infra/packages/resources/src/resources/cluster.ts"
  - "infra/packages/resources/src/resources/datadog.ts"
  - "infra/packages/resources/src/resources/dynamodb.ts"
  - "infra/packages/resources/src/resources/frecency.ts"
  - "infra/packages/resources/src/resources/image.ts"
  - "infra/packages/resources/src/resources/load_balancer.ts"
  - "infra/packages/resources/src/resources/queue.ts"
  - "infra/packages/resources/src/resources/queue_alarms.ts"
  - "infra/packages/resources/src/resources/rds.ts"
  - "infra/packages/resources/src/resources/redis.ts"
  - "infra/packages/resources/src/resources/role.ts"
  - "infra/packages/service/src/cluster.ts"
  - "infra/packages/service/src/dynamodb.ts"
  - "infra/packages/service/src/jwt.ts"
  - "infra/packages/service/src/load_balancer.ts"
  - "infra/packages/service/src/macrodb.ts"
  - "infra/packages/service/src/route.ts"
  - "infra/packages/service/src/service.ts"
  - "infra/packages/service/src/service_alarms.ts"
  - "infra/packages/service/src/service_autoscaling.ts"
  - "infra/packages/shared/src/macro_api_token.ts"
  - "infra/packages/shared/src/macro_notify.ts"
  - "infra/packages/shared/src/search_event_queue.ts"
  - "infra/stacks/authentication-service/index.ts"
  - "infra/stacks/authentication-service/service.ts"
  - "infra/stacks/authentication-service/user-link-cleanup-lambda.ts"
  - "infra/stacks/bulk-upload/index.ts"
  - "infra/stacks/bulk-upload/upload-bucket.ts"
  - "infra/stacks/bulk-upload/upload-extractor-lambda-handler.ts"
  - "infra/stacks/bulk-upload/upload-extractor-lambda-trigger.ts"
  - "infra/stacks/bulk-upload/upload-queue.ts"
  - "infra/stacks/cloud-storage-cache/index.ts"
  - "infra/stacks/cloud-storage-service/cloud-storage-service.ts"
  - "infra/stacks/cloud-storage-service/delete-chat-handler.ts"
  - "infra/stacks/cloud-storage-service/delete-document-handler.ts"
  - "infra/stacks/cloud-storage-service/docx-unzip-bucket.ts"
  - "infra/stacks/cloud-storage-service/docx-unzip-handler-lambda.ts"
  - "infra/stacks/cloud-storage-service/index.ts"
  - "infra/stacks/comms-service/comms-service.ts"
  - "infra/stacks/comms-service/index.ts"
  - "infra/stacks/connection-gateway/connection_gateway.ts"
  - "infra/stacks/connection-gateway/connection_table.ts"
  - "infra/stacks/connection-gateway/index.ts"
  - "infra/stacks/contacts-service/index.ts"
  - "infra/stacks/contacts-service/service.ts"
  - "infra/stacks/convert-service/index.ts"
  - "infra/stacks/convert-service/service.ts"
  - "infra/stacks/delete-document-worker/index.ts"
  - "infra/stacks/delete-document-worker/worker.ts"
  - "infra/stacks/deleted-item-poller/index.ts"
  - "infra/stacks/deleted-item-poller/lambda.ts"
  - "infra/stacks/dlp-handler/dlp-handler.ts"
  - "infra/stacks/dlp-handler/index.ts"
  - "infra/stacks/document-cognition-service/document-cognition-service.ts"
  - "infra/stacks/document-cognition-service/index.ts"
  - "infra/stacks/document-storage/cloud-storage-cache.ts"
  - "infra/stacks/document-storage/dynamodb.ts"
  - "infra/stacks/document-storage/index.ts"
  - "infra/stacks/document-storage/replication-bucket.ts"
  - "infra/stacks/document-text-extractor/document-text-extractor.ts"
  - "infra/stacks/document-text-extractor/index.ts"
  - "infra/stacks/email-service/attachments-bucket.ts"
  - "infra/stacks/email-service/index.ts"
  - "infra/stacks/email-service/refresh_lambda.ts"
  - "infra/stacks/email-service/s3-cloudfront-distribution.ts"
  - "infra/stacks/email-service/scheduled_lambda.ts"
  - "infra/stacks/email-service/service.ts"
  - "infra/stacks/email-suppression/email-suppression.ts"
  - "infra/stacks/email-suppression/index.ts"
  - "infra/stacks/experiment-service/index.ts"
  - "infra/stacks/experiment-service/service.ts"
  - "infra/stacks/fusion-auth/.eslintrc.js"
  - "infra/stacks/fusion-auth/.gitignore"
  - "infra/stacks/fusion-auth/Pulumi.dev.yaml"
  - "infra/stacks/fusion-auth/Pulumi.prod.yaml"
  - "infra/stacks/fusion-auth/Pulumi.yaml"
  - "infra/stacks/fusion-auth/README.md"
  - "infra/stacks/fusion-auth/database.ts"
  - "infra/stacks/fusion-auth/fusionauth-service.ts"
  - "infra/stacks/fusion-auth/index.ts"
  - "infra/stacks/fusion-auth/package.json"
  - "infra/stacks/fusion-auth/resources/load_balancer.ts"
  - "infra/stacks/fusion-auth/resources/shared.ts"
  - "infra/stacks/fusion-auth/resources/vpc.ts"
  - "infra/stacks/fusion-auth/templates/email_verification_email.html"
paths_total: 139
severity: internal
source: enriched
---

# fix(iac) : infra to support bun check

[#574](https://github.com/macro-inc/macro/pull/574), merged 2025-12-11.

## Symptom

The infrastructure workspace could not type-check its imports.

## Root cause

The shared infrastructure code used import paths that the workspace TypeScript checker could not resolve.

## Fix

Infrastructure packages and stacks switch to relative imports, and the authentication stack is moved into `infra/stacks`. `infra/package.json` adds a `check` script that runs `tsc --noEmit`, and `.github/workflows/code-check-infra.yml` adds a job that invokes it.

## How it was found

_not recorded_

## Prevention

`.github/workflows/code-check-infra.yml` adds a type-check job for matching, non-draft pull requests.

## Prior art

None found.
