---
pr: 3999
title: "fix(ci): add handoff artifact verification and sticky-disk visibility buffer"
date: 2026-06-11
area: "ci"
crates: []
paths:
  - ".github/actions/deploy-cloud-storage-pulumi/action.yml"
  - ".github/workflows/deploy-all-services.yml"
severity: ci
source: enriched
---

# fix(ci): add handoff artifact verification and sticky-disk visibility buffer

[#3999](https://github.com/macro-inc/macro/pull/3999), merged 2026-06-11.

## Symptom

Deploy jobs could clone a sticky disk that lacked the prebuilt binary or Lambda archive and fail while reading the handoff.

## Root cause

The artifact snapshot could take tens of seconds to become visible after the build wrote it. The downstream deploy could start before that interval elapsed.

## Fix

`.github/workflows/deploy-all-services.yml` flushes handoff archives, logs size and SHA-256 receipts, and adds a 90-second wait before deploy jobs proceed. Deploy jobs use read-only mounts, and `.github/actions/deploy-cloud-storage-pulumi/action.yml` checks for the archives and logs their receipts on read.

## How it was found

The PR body records snapshot visibility delays of 41 to 75 seconds and deploy jobs observing empty clones.

## Prevention

The deploy action fails early with directory and mount diagnostics if a handoff archive is missing. The build and deploy receipts record the archive size and hash on each side.

## Prior art

None found.
