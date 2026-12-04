---
pr: 3960
title: "fix(email): disallow single quote in email parser"
date: 2026-06-10
area: "email"
crates: []
paths:
  - "rust/cloud-storage/authentication_service/src/api/webhooks/user/create_user_webhook.rs"
  - "rust/cloud-storage/email_validator/src/lib.rs"
  - "rust/cloud-storage/macro_user_id/src/email.rs"
  - "rust/cloud-storage/macro_user_id/src/email/tests.rs"
severity: user-facing
source: enriched
---

# fix(email): disallow single quote in email parser

[#3960](https://github.com/macro-inc/macro/pull/3960), merged 2026-06-10.

## Symptom

_not recorded_

## Root cause

The upstream identity provider accepted addresses the application email parser rejected, including a single quote in the local part.

## Fix

Validate the email in `create_user_webhook.rs` before accepting user creation. Remove the single quote from the accepted local-part characters in both `email_validator` and `macro_user_id`.

## How it was found

_not recorded_

## Prevention

Added rejection cases in `email_validator/src/lib.rs` and `macro_user_id/src/email/tests.rs`.

## Prior art

None found.
