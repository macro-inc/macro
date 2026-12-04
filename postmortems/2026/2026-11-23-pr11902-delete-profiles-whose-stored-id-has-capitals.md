---
pr: 11902
title: "fix(auth): delete profiles whose stored id has capitals"
date: 2026-11-23
area: "auth"
crates:
  - "authentication_service"
  - "macro_db_client"
paths:
  - ".sqlx/query-9dbe4b192519e7c736a47bd39b923e20d91946ef943fb9843527233b340fd229.json"
  - "crates/macro_db_client/src/user/delete_user.rs"
  - "crates/macro_db_client/src/user/delete_user/test.rs"
  - "services/authentication_service/AGENTS.md"
  - "services/authentication_service/src/service/user/delete_user.rs"
  - "services/authentication_service/src/service/user/delete_user/test.rs"
severity: user-facing
source: enriched
---

# fix(auth): delete profiles whose stored id has capitals

[#11902](https://github.com/macro-inc/macro/pull/11902), merged 2026-11-23.

## Symptom

Account deletion could stop after earlier cleanup while leaving a legacy profile and account or billing records behind.

## Root cause

The webhook canonicalized the profile ID to lowercase, but the profile delete used case-sensitive equality. Older mixed-case IDs returned `RowNotFound`.

## Fix

Match profile IDs case-insensitively within the owning account in `macro_db_client/src/user/delete_user.rs`. Return the deleted profile information so cleanup can continue.

## How it was found

_not recorded_

## Prevention

Add mixed-case profile and deletion workflow cases in `crates/macro_db_client/src/user/delete_user/test.rs` and `services/authentication_service/src/service/user/delete_user/test.rs`.

## Prior art

None found.
