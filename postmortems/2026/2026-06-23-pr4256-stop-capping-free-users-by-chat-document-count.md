---
pr: 4256
title: "fix(paywall): stop capping free users by chat/document count (macro-1986)"
date: 2026-06-23
area: "paywall"
crates: []
paths:
  - "rust/cloud-storage/Cargo.lock"
  - "rust/cloud-storage/document_cognition_service/src/api/chats/mod.rs"
  - "rust/cloud-storage/macro_middleware/Cargo.toml"
  - "rust/cloud-storage/macro_middleware/src/user_permissions/mod.rs"
  - "rust/cloud-storage/macro_middleware/src/user_permissions/validate_user_quota.rs"
severity: user-facing
source: enriched
---

# fix(paywall): stop capping free users by chat/document count (macro-1986)

[#4256](https://github.com/macro-inc/macro/pull/4256), merged 2026-06-23.

## Symptom

Free users could hit a quota based on how many chats or documents they had.

## Root cause

The creation route used `validate_user_quota` from `macro_middleware` to enforce the count-based cap.

## Fix

The chat router removes quota middleware from creation. `macro_middleware` deletes `validate_user_quota` and drops its dependency on `user_quota`.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
