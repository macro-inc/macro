---
pr: 1251
title: "fix(sfs): Dynamo permissions"
date: 2026-01-29
area: "sfs"
crates: []
paths:
  - "infra/stacks/static-file-service/static-file-service.ts"
  - "rust/cloud-storage/static_file_service/src/service/dynamodb/client.rs"
severity: user-facing
source: enriched
---

# fix(sfs): Dynamo permissions

[#1251](https://github.com/macro-inc/macro/pull/1251), merged 2026-01-29.

## Symptom

The static file service's bulk endpoint lacked permission to run DynamoDB batch operations.

## Root cause

The service role in `static-file-service.ts` omitted the DynamoDB batch get and write actions.

## Fix

Add `dynamodb:BatchGetItem` and `dynamodb:BatchWriteItem` to the role. `DynamodbClient` also propagates errors directly from request construction and execution.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
