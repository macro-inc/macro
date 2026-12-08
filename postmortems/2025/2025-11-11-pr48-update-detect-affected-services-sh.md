---
pr: 48
title: "fix(ci): update detect-affected-services.sh"
date: 2025-11-11
area: "ci"
crates: []
paths:
  - ".github/scripts/detect-affected-services.sh"
severity: ci
source: enriched
---

# fix(ci): update detect-affected-services.sh

[#48](https://github.com/macro-inc/macro/pull/48), merged 2025-11-11.

## Symptom

The `deploy-cloud-storage-on-push` workflow missed changes under `rust/cloud-storage/`.

## Root cause

`.github/scripts/detect-affected-services.sh` filtered paths, extracted package names, and selected the workspace using the old `cloud-storage/` location.

## Fix

`.github/scripts/detect-affected-services.sh` now uses `rust/cloud-storage/` for the changed-file filter and package name match. It also enters `rust/cloud-storage` before reading workspace metadata.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
