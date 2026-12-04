---
pr: 8056
title: "fix(auth): allow OAuth callbacks to www.macro.com"
date: 2026-10-14
area: "auth"
crates:
  - "authentication_service"
paths:
  - "docs/AGENT_GUIDE/login.md"
  - "services/authentication_service/src/api/login/sso.rs"
  - "services/authentication_service/src/api/login/sso/tests.rs"
  - "services/authentication_service/src/api/oauth2/test.rs"
severity: user-facing
source: backfilled
---

# fix(auth): allow OAuth callbacks to www.macro.com

[#8056](https://github.com/macro-inc/macro/pull/8056), merged 2026-10-14.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Connecting Gmail/calendar from `https://www.macro.com` returns to `/app/inbox-link-callback` on that host, but the OAuth callback rejected it with `provided original_url is not allowed`.

Add the exact HTTPS `www.macro.com` host to the existing redirect allowlist. Regression coverage checks raw and encoded callback URLs, while continuing to reject HTTP and lookalike domains. This also covers the shared SSO validator.

Task: https://macro.com/app/task/01a13b63-ac2d-7afd-82ce-ab3f52b11b10

Validation:
- `cargo test -p authentication_service`, with `SQLX_OFFLINE` unset.
- `just check`.
- Real Google consent was not exercised; the callback URL validation is covered directly by service tests.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `services/authentication_service/src/api/login/sso/tests.rs`

## Prior art

_not recorded_
