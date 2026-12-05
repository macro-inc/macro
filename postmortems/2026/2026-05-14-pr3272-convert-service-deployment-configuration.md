---
pr: 3272
title: "fix convert service deployment configuration"
date: 2026-05-14
area: "unknown"
crates: []
paths:
  - ".github/services-config.json"
  - "rust/cloud-storage/Dockerfile.convert_service.prebuilt"
severity: user-facing
source: enriched
---

# fix convert service deployment configuration

[#3272](https://github.com/macro-inc/macro/pull/3272), merged 2026-05-14.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

`.github/services-config.json` registers the conversion service's source, stack, and binary with deployment configuration. `rust/cloud-storage/Dockerfile.convert_service.prebuilt` removes the checksum verification step for the Collabora archive.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
