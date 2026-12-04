---
pr: 1588
title: "fix(infra): resolve OpenSearch CloudWatch log resource policy"
date: 2026-02-19
area: "infra"
crates: []
paths:
  - "infra/stacks/opensearch/index.ts"
severity: internal
source: backfilled
---

# fix(infra): resolve OpenSearch CloudWatch log resource policy

[#1588](https://github.com/macro-inc/macro/pull/1588), merged 2026-02-19.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

- Pulumi Output values were passed directly into JSON.stringify() for the CloudWatch Logs resource policy, which resulted in error messages instead of actual log group ARNs
- This caused OpenSearch to fail enabling CloudWatch log publishing because the resource policy did not grant permissions on the correct resources
- Fixed by using pulumi.all() to resolve the ARNs before calling JSON.stringify()

## How it was found

_not recorded_

## Prevention

- [x] Verified fix on dev: pulumi up succeeded and CloudWatch logs now show as enabled in AWS console
- [ ] Deploy to prod via pulumi up on the opensearch prod stack

## Prior art

_not recorded_
