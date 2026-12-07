---
pr: 346
title: "fix(iac): do not auto-create lifecycle policy for ecr repositories"
date: 2025-11-26
area: "iac"
crates: []
paths:
  - "infra/packages/service/src/ecr.ts"
severity: internal
source: enriched
---

# fix(iac): do not auto-create lifecycle policy for ecr repositories

[#346](https://github.com/macro-inc/macro/pull/346), merged 2025-11-26.

## Symptom

Provisioning an ECR image repository also provisioned a lifecycle policy.

## Root cause

 `EcrImage` in `infra/packages/service/src/ecr.ts` used repository options that left the default lifecycle policy enabled.

## Fix

 `EcrImage` sets `lifecyclePolicy.skip` to true. This suppresses automatic lifecycle policy creation for those repositories.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
