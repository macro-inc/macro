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
source: enriched
---

# fix(email): allow single quote in email and only check at user creation

[#4070](https://github.com/macro-inc/macro/pull/4070), merged 2026-06-15.

## Symptom

Email addresses with single quotes in the local part could be rejected.

## Root cause

`email_validator` and the `macro_user_id` atom parser omitted the single quote from their allowed characters.

## Fix

Restore the character to the local-part regex and atom parser. The domain parser and regex remain subject to their existing domain rules.

## How it was found

_not recorded_

## Prevention

Removed the affected invalid-address cases from `email_validator/src/lib.rs` and `macro_user_id/src/email/tests.rs`.

## Prior art

- [#3960](https://github.com/macro-inc/macro/pull/3960): Introduced the parser restrictions that this partially reverted.
