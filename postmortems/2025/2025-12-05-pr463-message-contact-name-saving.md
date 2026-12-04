---
pr: 463
title: "fix(email-service): Message contact name saving"
date: 2025-12-05
area: "email-service"
crates: []
paths:
  - "rust/cloud-storage/email_db_client/src/contacts/normalize.rs"
  - "rust/cloud-storage/email_db_client/src/contacts/normalize/tests.rs"
severity: user-facing
source: backfilled
---

# fix(email-service): Message contact name saving

[#463](https://github.com/macro-inc/macro/pull/463), merged 2025-12-05.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Updating the `normalize_contact` logic to not include the name for a contact if it contains an email address. Often times Gmail will return the user's email address as both their email_address and name. We only want to store a contact name if it's actually their name, as this will pollute the recipient selector now that we are including email contact names in it.

Once merged and deployed I will clean up the contact names in dev/prod using a simple UPDATE query.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `rust/cloud-storage/email_db_client/src/contacts/normalize/tests.rs`

## Prior art

_not recorded_
