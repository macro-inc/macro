---
pr: 3989
title: "fix(ci): resolve self-deadlock cancelling all on-push dev deploys"
date: 2026-06-11
area: "ci"
crates: []
paths:
  - ".github/workflows/deploy-cloud-storage-on-push.yml"
severity: ci
source: enriched
---

# fix(ci): resolve self-deadlock cancelling all on-push dev deploys

[#3989](https://github.com/macro-inc/macro/pull/3989), merged 2026-06-11.

## Symptom

Development deployment runs triggered by pushes were canceled with a workflow deadlock error.

## Root cause

The push wrapper and the reusable deployment workflow both requested the `deploy-all-services-dev` concurrency group on the same run.

## Fix

Remove wrapper-level concurrency from `.github/workflows/deploy-cloud-storage-on-push.yml`. The called workflow still serializes development deployments.

## How it was found

GitHub Actions reported a deadlock between the top-level workflow and the called deployment workflow.

## Prevention

No new regression test added.

## Prior art

None found.
