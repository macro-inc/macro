---
pr: 4181
title: "fix: deploy generic service"
date: 2026-06-18
area: "repo"
crates: []
paths:
  - ".github/actions/deploy-cloud-storage-pulumi/action.yml"
  - ".github/actions/preview-cloud-storage-pulumi/action.yml"
  - ".github/scripts/detect-affected-services.sh"
  - ".github/workflows/code-check-cloud-storage.yml"
  - ".github/workflows/reusable-deploy-service.yml"
severity: ci
source: enriched
---

# fix: deploy generic service

[#4181](https://github.com/macro-inc/macro/pull/4181), merged 2026-06-18.

## Symptom

_not recorded_

## Root cause

The cloud-storage deployment and preview workflows still invoked the previous Lambda build script, and affected-service detection did not match the Nix script path.

## Fix

The deployment and preview actions build Lambda artifacts with `build-cloud-storage-lambdas-nix.sh` and extract the archive into the cloud-storage workspace. `reusable-deploy-service.yml` uses the same build script, and affected-service and CI path filters include it.

## How it was found

_not recorded_

## Prevention

`.github/workflows/code-check-cloud-storage.yml` includes changes to the Nix Lambda build script in its path filter.

## Prior art

None found.
