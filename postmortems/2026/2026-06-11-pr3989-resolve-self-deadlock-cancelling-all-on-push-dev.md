---
pr: 3989
title: "fix(ci): resolve self-deadlock cancelling all on-push dev deploys"
date: 2026-06-11
area: "ci"
crates: []
paths:
  - ".github/workflows/deploy-cloud-storage-on-push.yml"
severity: ci
source: backfilled
---

# fix(ci): resolve self-deadlock cancelling all on-push dev deploys

[#3989](https://github.com/macro-inc/macro/pull/3989), merged 2026-06-11.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

A called workflow's top-level concurrency group is honored for workflow_call runs — so the on-push wrapper declaring the same deploy-all-services-dev group as the workflow it calls made every run acquire the group twice; GitHub detects this as a deadlock and cancels ('between a top level workflow and Deploy Cloud Storage Services'), leaving dev without deploys since the merge.

Drop the wrapper's concurrency block: the called workflow's group alone provides the per-environment serialization (and queued-push coalescing) the wrapper duplicated. release-production never hit this because its caller-level group string differs from the callee's.

https://claude.ai/code/session_0144BqNCnE75AX6LSyEBoGtL

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
