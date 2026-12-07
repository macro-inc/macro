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
source: enriched
---

# fix(macro_config): support LocalOrRemoteSecret

[#4140](https://github.com/macro-inc/macro/pull/4140), merged 2026-06-16.

## Symptom

Remote secret fields in configuration remained unresolved after loading the environment.

## Root cause

The `macro_config` derive logic built the config from environment values without a subsequent secret resolution step.

## Fix

Generate an asynchronous `resolve_remote_secrets` method for supported config fields. Call it after `Config::from_env()` in `document_storage_service/src/main.rs` to resolve `LocalOrRemoteSecret` values.

## How it was found

_not recorded_

## Prevention

`macro_config/src/test.rs` adds `macro_config_derived_resolve_remote_secrets_resolves_local_or_remote_fields`.

## Prior art

None found.
