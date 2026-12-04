---
pr: 1447
title: "fix(email): Populate null contact names"
date: 2026-02-10
area: "email"
crates: []
paths:
  - "rust/cloud-storage/Cargo.lock"
  - "rust/cloud-storage/email_db_client/.sqlx/query-74e411c5bdc9a4ee3f96bf4b09fd3506f32146eb21d6714d60136850e9d849bf.json"
  - "rust/cloud-storage/email_db_client/fixtures/update_missing_contact_names.sql"
  - "rust/cloud-storage/email_db_client/src/contacts/upsert_message.rs"
  - "rust/cloud-storage/email_db_client/src/contacts/upsert_message/tests.rs"
  - "rust/cloud-storage/email_utils/Cargo.toml"
  - "rust/cloud-storage/email_utils/src/lib.rs"
  - "rust/cloud-storage/email_utils/src/tests.rs"
severity: user-facing
source: backfilled
---

# fix(email): Populate null contact names

[#1447](https://github.com/macro-inc/macro/pull/1447), merged 2026-02-10.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

**Contact name backfill**
- When upserting message contacts, existing contacts with `NULL` names are now updated if a name is provided in the incoming data
- Added `update_missing_contact_names` function that batch-updates contacts using a single efficient query
- Only updates contacts where `name IS NULL` — never overwrites existing names

**Generic email detection improvements**
- Improve generic email detection

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `rust/cloud-storage/email_db_client/src/contacts/upsert_message/tests.rs`
- `rust/cloud-storage/email_utils/src/tests.rs`

## Prior art

_not recorded_
