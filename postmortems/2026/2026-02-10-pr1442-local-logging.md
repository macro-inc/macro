---
pr: 1442
title: "fix local logging"
date: 2026-02-10
area: "unknown"
crates: []
paths:
  - "rust/cloud-storage/macro_entrypoint/src/lib.rs"
severity: user-facing
source: backfilled
---

# fix local logging

[#1442](https://github.com/macro-inc/macro/pull/1442), merged 2026-02-10.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Removing the env filter was causing weirdness when running locally not in docker. I'll investigate and fix the docker version later

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
