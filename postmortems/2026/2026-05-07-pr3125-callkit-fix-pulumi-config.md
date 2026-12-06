---
pr: 3125
title: "fix[callkit]: fix pulumi config"
date: 2026-05-07
area: "unknown"
crates: []
paths:
  - "infra/stacks/cloud-storage-service/Pulumi.dev.yaml"
  - "infra/stacks/cloud-storage-service/Pulumi.prod.yaml"
severity: internal
source: enriched
---

# fix[callkit]: fix pulumi config

[#3125](https://github.com/macro-inc/macro/pull/3125), merged 2026-05-07.

## Symptom

_not recorded_

## Root cause

The dev and production cloud storage stack configs lacked `cloud-storage-service:apple_bundle_id`.

## Fix

Add the bundle ID configuration key to `Pulumi.dev.yaml` and `Pulumi.prod.yaml`. Both stacks reference the production bundle ID entry.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
