---
pr: 674
title: "fix(auth-service): Only fallback to contact name for empty Macro name"
date: 2025-12-16
area: "auth-service"
crates: []
paths:
  - "rust/cloud-storage/macro_db_client/.sqlx/query-18fb7105aab4316c3b3b13531513d7885f651652b20ad9b4234b8935bed6958a.json"
  - "rust/cloud-storage/macro_db_client/.sqlx/query-cd2334cf312dee1e9b230cce0d7b26999ba3ac23f89c8882c144d4c9a657e235.json"
  - "rust/cloud-storage/macro_db_client/fixtures/user_names_with_email.sql"
  - "rust/cloud-storage/macro_db_client/src/user/get_user_name.rs"
  - "rust/cloud-storage/macro_db_client/src/user/get_user_name/tests.rs"
severity: user-facing
source: backfilled
---

# fix(auth-service): Only fallback to contact name for empty Macro name

[#674](https://github.com/macro-inc/macro/pull/674), merged 2025-12-16.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

If the user has their first name set in macro, don't fallback to using their email contact last name. Only use email contact name if the user has neither their first nor last name set in macro.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `rust/cloud-storage/macro_db_client/src/user/get_user_name/tests.rs`

## Prior art

_not recorded_
