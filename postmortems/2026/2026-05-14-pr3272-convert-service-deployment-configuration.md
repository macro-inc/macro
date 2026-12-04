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
source: backfilled
---

# fix convert service deployment configuration

[#3272](https://github.com/macro-inc/macro/pull/3272), merged 2026-05-14.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

This PR removes the checksum check on the collabora asset.

I investigated vendoring this file but its quite large to be committing to this repo and I don't want to stand something else up right now.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
