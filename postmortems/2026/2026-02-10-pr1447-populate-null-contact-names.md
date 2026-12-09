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
source: enriched
---

# fix(email): Populate null contact names

[#1447](https://github.com/macro-inc/macro/pull/1447), merged 2026-02-10.

## Symptom

An email contact with a missing name stayed unnamed after a later message supplied a
name.

## Root cause

`upsert_message_contacts` reused IDs for existing addresses without updating their null
names.

## Fix

`rust/cloud-storage/email_db_client/src/contacts/upsert_message.rs` collects incoming
names for known contact IDs and batch-updates rows with `name IS NULL`.
`rust/cloud-storage/email_utils/src/lib.rs` also changes automated address detection.

## How it was found

_not recorded_

## Prevention

`rust/cloud-storage/email_db_client/src/contacts/upsert_message/tests.rs` adds null-name
update coverage backed by `fixtures/update_missing_contact_names.sql`.
`rust/cloud-storage/email_utils/src/tests.rs` adds generic-address detection tests.

## Prior art

None found.
