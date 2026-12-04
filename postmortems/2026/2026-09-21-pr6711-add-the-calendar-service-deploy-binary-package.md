---
pr: 6711
title: "fix(nix): add the calendar-service deploy binary package"
date: 2026-09-21
area: "nix"
crates: []
paths:
  - "nix/cloud-storage.nix"
severity: user-facing
source: backfilled
---

# fix(nix): add the calendar-service deploy binary package

[#6711](https://github.com/macro-inc/macro/pull/6711), merged 2026-09-21.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

PR #6623 added calendar-service to the Deploy-on-Push build matrix but never added the matching Nix package, so the "Build calendar-service binaries" job fails to evaluate `deploy-service-binaries-calendar-service`. Because that matrix job fails, the pipeline's migrate-db and deploy-services jobs are skipped for the whole run, so every push to main currently deploys nothing to dev for all services. This adds the missing `calendar-service` entry to `deployServiceBinaryDefinitions` in `nix/cloud-storage.nix`, in the same shape as its neighbours, which restores the derivation the CI job builds.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
