---
pr: 175
title: "fix(ci): fix the build cache for cloud-storage-cache to be a different tag"
date: 2025-11-17
area: "ci"
crates: []
paths:
  - ".github/workflows/build-cloud-storage-cache.yml"
severity: ci
source: enriched
---

# fix(ci): fix the build cache for cloud-storage-cache to be a different tag

[#175](https://github.com/macro-inc/macro/pull/175), merged 2025-11-17.

## Symptom

_not recorded_

## Root cause

In `.github/workflows/build-cloud-storage-cache.yml`, both the registry cache exporter and the published image wrote to the `latest` tag.

## Fix

The workflow reads and writes BuildKit cache data under `buildcache`. The image continues to publish under `latest`, so the two outputs use separate registry references.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
