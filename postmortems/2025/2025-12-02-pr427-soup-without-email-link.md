---
pr: 427
title: "fix(soup): soup without email link"
date: 2025-12-02
area: "soup"
crates: []
paths:
  - "rust/cloud-storage/soup/Cargo.toml"
  - "rust/cloud-storage/soup/src/domain/models.rs"
  - "rust/cloud-storage/soup/src/domain/service/tests.rs"
  - "rust/cloud-storage/soup/src/inbound/axum_router.rs"
  - "rust/cloud-storage/soup/src/inbound/axum_router/tests.rs"
severity: user-facing
source: backfilled
---

# fix(soup): soup without email link

[#427](https://github.com/macro-inc/macro/pull/427), merged 2025-12-02.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

This PR fixes an issue where soup would fail if the user does not have an email link.
There is unit tests for the changed behaviour

- **support soup when email link not found**
- **add tests**

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `rust/cloud-storage/soup/src/domain/service/tests.rs`
- `rust/cloud-storage/soup/src/inbound/axum_router/tests.rs`

## Prior art

_not recorded_
