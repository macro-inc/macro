---
pr: 64
title: "fix(soup): cursor deserialization"
date: 2025-11-11
area: "soup"
crates: []
paths:
  - "rust/cloud-storage/Cargo.lock"
  - "rust/cloud-storage/models_pagination/src/axum.rs"
  - "rust/cloud-storage/models_pagination/src/cursor.rs"
  - "rust/cloud-storage/soup/Cargo.toml"
  - "rust/cloud-storage/soup/src/domain/models.rs"
  - "rust/cloud-storage/soup/src/domain/service.rs"
  - "rust/cloud-storage/soup/src/domain/service/tests.rs"
  - "rust/cloud-storage/soup/src/inbound/axum_router.rs"
  - "rust/cloud-storage/soup/src/inbound/axum_router/tests.rs"
severity: user-facing
source: backfilled
---

# fix(soup): cursor deserialization

[#64](https://github.com/macro-inc/macro/pull/64), merged 2025-11-11.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Fixes a bug where soup could produce a cursor which could not later be deserialized.

There are unit tests for all changed behaviour

- **update tests**
- **update impls**

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `rust/cloud-storage/soup/src/domain/service/tests.rs`
- `rust/cloud-storage/soup/src/inbound/axum_router/tests.rs`

## Prior art

_not recorded_
