---
pr: 1143
title: "fix: handle ip context automatically for local environment"
date: 2026-01-23
area: "repo"
crates: []
paths:
  - "rust/cloud-storage/Cargo.lock"
  - "rust/cloud-storage/macro_middleware/Cargo.toml"
  - "rust/cloud-storage/macro_middleware/src/tracking/mod.rs"
severity: user-facing
source: enriched
---

# fix: handle ip context automatically for local environment

[#1143](https://github.com/macro-inc/macro/pull/1143), merged 2026-01-23.

## Symptom

Local Docker runs did not automatically attach IP context when built without `local_auth`.

## Root cause

In `macro_middleware/src/tracking/mod.rs`, the automatic IP context path depended on the compile-time `local_auth` feature.

## Fix

Use `Environment::new_or_prod()` to select the local IP context path at runtime. Add the `macro_env` dependency needed for that check.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
