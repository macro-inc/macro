---
pr: 4070
title: "fix(email): allow single quote in email and only check at user creation"
date: 2026-06-15
area: "email"
crates: []
paths:
  - "rust/cloud-storage/email_validator/src/lib.rs"
  - "rust/cloud-storage/macro_user_id/src/email.rs"
  - "rust/cloud-storage/macro_user_id/src/email/tests.rs"
severity: user-facing
source: backfilled
---

# fix(email): allow single quote in email and only check at user creation

[#4070](https://github.com/macro-inc/macro/pull/4070), merged 2026-06-15.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Reverts parts of https://github.com/macro-inc/macro/pull/3960

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `rust/cloud-storage/macro_user_id/src/email/tests.rs`

## Prior art

_not recorded_
