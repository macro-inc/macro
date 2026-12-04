---
pr: 435
title: "fix(iac): bulk upload lambda permissions"
date: 2025-12-03
area: "iac"
crates: []
paths:
  - "infra/stacks/bulk-upload/upload-extractor-lambda-handler.ts"
severity: internal
source: backfilled
---

# fix(iac): bulk upload lambda permissions

[#435](https://github.com/macro-inc/macro/pull/435), merged 2025-12-03.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

The permissions on the upload_extractor role were becoming out of sync in pulumi due to using both `managedPolicyArns` and manually attaching roles to the permission. `managedPolicyArns` behave much better in pulumi for being in sync.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
