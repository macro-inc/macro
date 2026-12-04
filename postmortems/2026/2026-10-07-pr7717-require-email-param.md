---
pr: 7717
title: "fix(passwordless): require email param"
date: 2026-10-07
area: "passwordless"
crates:
  - "authentication_service"
paths:
  - "services/authentication_service/src/api/oauth/passwordless_callback.rs"
severity: user-facing
source: enriched
---

# fix(passwordless): require email param

[#7717](https://github.com/macro-inc/macro/pull/7717), merged 2026-10-07.

## Symptom

_not recorded_

## Root cause

The passwordless callback treated the email parameter as optional.

## Fix

In `authentication_service/src/api/oauth/passwordless_callback.rs`, the handler requires the email parameter and checks the passwordless code. A code mismatch returns unauthorized.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
