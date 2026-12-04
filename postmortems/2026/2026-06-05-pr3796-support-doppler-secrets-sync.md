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
source: enriched
---

# fix(authentication_service): support doppler secrets sync

[#3796](https://github.com/macro-inc/macro/pull/3796), merged 2026-06-05.

## Symptom

_not recorded_

## Root cause

The runtime environment helpers in `macro_env_var` read individual environment variables, so they could not use a synchronized JSON secret payload.

## Fix

`read_env` and `maybe_read_env` look up values in `APP_SECRETS_JSON` before falling back to direct environment values. The authentication stack configures the synchronized secret and grants the execution role permission to read it.

## How it was found

_not recorded_

## Prevention

`rust/cloud-storage/macro_env_var/src/tests.rs` extends coverage for JSON-backed runtime environment reads.

## Prior art

None found.
