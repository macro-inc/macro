---
pr: 2402
title: "fix(ci): runner race condition"
date: 2026-04-06
area: "ci"
crates: []
paths:
  - ".github/workflows/reusable-deploy-service.yml"
severity: ci
source: enriched
---

# fix(ci): runner race condition

[#2402](https://github.com/macro-inc/macro/pull/2402), merged 2026-04-06.

## Symptom

Some service deployment jobs never got a runner.

## Root cause

The reusable deploy workflow used the same `github.run_id` for all service jobs in a matrix, so runner launches shared a run identifier.

## Fix

In `.github/workflows/reusable-deploy-service.yml`, append `inputs.service-name` to the run identifier. This gives each service its own runner identifier within the workflow run.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
