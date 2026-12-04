---
pr: 3838
title: "fix(environment): add aliases to environment for config loading"
date: 2026-06-08
area: "environment"
crates: []
paths:
  - "rust/cloud-storage/macro_env/src/lib.rs"
severity: user-facing
source: backfilled
---

# fix(environment): add aliases to environment for config loading

[#3838](https://github.com/macro-inc/macro/pull/3838), merged 2026-06-08.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

The new macro_config was failing to serialize the env var due to serde. So adding these aliases makes things work for both doppler and local setup

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
