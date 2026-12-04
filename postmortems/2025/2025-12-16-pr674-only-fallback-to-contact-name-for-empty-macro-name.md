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
source: enriched
---

# fix(auth-service): Only fallback to contact name for empty Macro name

[#674](https://github.com/macro-inc/macro/pull/674), merged 2025-12-16.

## Symptom

A user's displayed name could combine a profile first name with an email contact's last name.

## Root cause

`get_user_names_with_email` in `macro_db_client/src/user/get_user_name.rs` applied its contact fallback separately to each name field.

## Fix

Use a shared condition for both fields. When either profile field is set, return both profile fields with placeholders mapped to null. Fall back to the contact name only when both profile fields are missing.

## How it was found

_not recorded_

## Prevention

`uses_macro_names_if_either_first_or_last_present` in `macro_db_client/src/user/get_user_name/tests.rs` covers profiles with only a first or last name using the expanded `fixtures/user_names_with_email.sql`.

## Prior art

None found.
