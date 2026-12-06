---
pr: 496
title: "fix(iac): trigger cloud-storage deploy on infra changes"
date: 2025-12-08
area: "iac"
crates: []
paths:
  - ".github/workflows/deploy-cloud-storage-on-push.yml"
severity: ci
source: enriched
---

# fix(iac): trigger cloud-storage deploy on infra changes

[#496](https://github.com/macro-inc/macro/pull/496), merged 2025-12-08.

## Symptom

A push that changed only infrastructure files did not trigger the cloud-storage deployment.

## Root cause

The push path filter in `.github/workflows/deploy-cloud-storage-on-push.yml` omitted `infra/**`.

## Fix

Add `infra/**` to the workflow's push paths. Infrastructure changes now qualify for the cloud-storage deployment workflow.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
