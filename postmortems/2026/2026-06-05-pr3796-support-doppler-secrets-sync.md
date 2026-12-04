---
pr: 3796
title: "fix(authentication_service): support doppler secrets sync"
date: 2026-06-05
area: "authentication_service"
crates: []
paths:
  - "infra/stacks/authentication-service/Pulumi.dev.yaml"
  - "infra/stacks/authentication-service/Pulumi.prod.yaml"
  - "infra/stacks/authentication-service/index.ts"
  - "infra/stacks/authentication-service/service.ts"
  - "rust/cloud-storage/Cargo.lock"
  - "rust/cloud-storage/authentication_service/src/config.rs"
  - "rust/cloud-storage/authentication_service/src/main.rs"
  - "rust/cloud-storage/macro_env_var/Cargo.toml"
  - "rust/cloud-storage/macro_env_var/src/lib.rs"
  - "rust/cloud-storage/macro_env_var/src/tests.rs"
severity: user-facing
source: backfilled
---

# fix(authentication_service): support doppler secrets sync

[#3796](https://github.com/macro-inc/macro/pull/3796), merged 2026-06-05.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Implemented JSON-backed runtime env loading for macro_env_var.

 Behavior now:
 - read_env("FOO") / maybe_read_env("FOO") first look in APP_SECRETS_JSON.
 - If JSON is missing, invalid, or lacks FOO, they fall back to normal env loading.
 - JSON values have priority over direct env vars.
 - String JSON values return as-is; non-string values use JSON .to_string().
 - new_comptime() and macro-generated types are unchanged.

It also updates the task execution role policy to allow reading the secrets

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `rust/cloud-storage/macro_env_var/src/tests.rs`

## Prior art

_not recorded_
