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
source: backfilled
---

# fix(iac): fix failing deploys

[#358](https://github.com/macro-inc/macro/pull/358), merged 2025-11-28.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

After bumping pulumi to fix #353, this caused a stack desync between what the latest version of pulumi expects and what our pulumi resources have. This resulted in a lot of builds failing that have queues or buckets mostly. The fix is to simply run pulumi up a few times and eventually it "fixes" itself and all is well.

For the things where the fix wasn't that simple I have this PR.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
