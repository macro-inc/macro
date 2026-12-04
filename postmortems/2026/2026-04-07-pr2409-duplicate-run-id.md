---
pr: 2409
title: "fix(ci): duplicate run-id"
date: 2026-04-07
area: "ci"
crates: []
paths:
  - ".github/workflows/deploy-all-services.yml"
  - ".github/workflows/deploy-cloud-storage-on-push.yml"
severity: ci
source: enriched
---

# fix(ci): duplicate run-id

[#2409](https://github.com/macro-inc/macro/pull/2409), merged 2026-04-07.

## Symptom

Deployment matrix jobs passed duplicate run IDs.

## Root cause

`deploy-all-services.yml` and `deploy-cloud-storage-on-push.yml` used the shared workflow run ID by itself for each service.

## Fix

Suffix the run ID with `matrix.service` in both workflows. Each service job now passes a distinct ID within a run.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
