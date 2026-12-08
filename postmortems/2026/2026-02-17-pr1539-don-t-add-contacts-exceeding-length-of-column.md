---
pr: 1539
title: "fix(email): Don't add contacts exceeding length of column"
date: 2026-02-17
area: "email"
crates: []
paths:
  - "rust/cloud-storage/email_db_client/src/contacts/upsert_sync.rs"
severity: user-facing
source: enriched
---

# fix(email): Don't add contacts exceeding length of column

[#1539](https://github.com/macro-inc/macro/pull/1539), merged 2026-02-17.

## Symptom

Contacts with email addresses exceeding the storage limit could reach the database upsert.

## Root cause

`upsert_contacts` in `rust/cloud-storage/email_db_client/src/contacts/upsert_sync.rs` did not check the address length during filtering.

## Fix

`upsert_contacts` now requires `email.len() < 310`. Longer inputs are skipped before the upsert.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
