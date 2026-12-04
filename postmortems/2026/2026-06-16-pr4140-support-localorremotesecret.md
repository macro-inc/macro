---
pr: 4140
title: "fix(macro_config): support LocalOrRemoteSecret"
date: 2026-06-16
area: "macro_config"
crates: []
paths:
  - ".github/workspace-dep-closures.json"
  - "rust/cloud-storage/Cargo.lock"
  - "rust/cloud-storage/document_storage_service/src/main.rs"
  - "rust/cloud-storage/macro_config/Cargo.toml"
  - "rust/cloud-storage/macro_config/src/lib.rs"
  - "rust/cloud-storage/macro_config/src/test.rs"
  - "rust/cloud-storage/macro_config_derive/src/lib.rs"
severity: user-facing
source: backfilled
---

# fix(macro_config): support LocalOrRemoteSecret

[#4140](https://github.com/macro-inc/macro/pull/4140), merged 2026-06-16.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

remote secrets weren't getting resolved automatically in the macro_config. this fixes that by allowing you to resolve the secrets after the config is created.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
