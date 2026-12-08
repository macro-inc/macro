---
pr: 5108
title: "fix(auth): add original_url allowlist"
date: 2026-07-23
area: "auth"
crates:
  - "authentication_service"
paths:
  - "services/authentication_service/src/api/login/sso.rs"
  - "services/authentication_service/src/api/login/sso/tests.rs"
severity: user-facing
source: enriched
---

# fix(auth): add original_url allowlist

[#5108](https://github.com/macro-inc/macro/pull/5108), merged 2026-07-23.

## Symptom

_not recorded_

## Root cause

The SSO login handler did not enforce a destination allowlist for the optional return URL.

## Fix

Add `is_allowed_original_url` in `services/authentication_service/src/api/login/sso.rs`. Validate the return destination against approved scheme and host combinations.

## How it was found

_not recorded_

## Prevention

Add allowlist coverage in `services/authentication_service/src/api/login/sso/tests.rs`.

## Prior art

None found.
