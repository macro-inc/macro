---
pr: 10245
title: "fix(auth): enforce the signup allowlist in develop again"
date: 2026-11-10
area: "auth"
crates:
  - "authentication_service"
paths:
  - "docs/agent-guide/login.md"
  - "services/authentication_service/AGENTS.md"
  - "services/authentication_service/README.md"
  - "services/authentication_service/src/config.rs"
  - "services/authentication_service/src/config/test.rs"
severity: user-facing
source: backfilled
---

# fix(auth): enforce the signup allowlist in develop again

[#10245](https://github.com/macro-inc/macro/pull/10245), merged 2026-11-10.

## Symptom

_not recorded_

## Root cause

Develop has accepted new accounts for any email address since #7561, which
forced the signup-allowlist bypass on for Develop in
`Config::signup_policy_for_environment`, whatever
`DEVELOPMENT_BYPASS_SIGNUP_ALLOWLIST` said. The hosted dev environment should
again be limited to `@macro.com` addresses and the configured allowlist.

## Fix

The signup policy is built once at startup and enforced by the FusionAuth
`user.create` webhook (transactional, `AbsoluteMajority`), so every new
FusionAuth user is checked: email codes (`/login/passwordless`, also used by
the MCP sign-in), Google, Microsoft and other providers, FusionAuth's login
page, and shared-mailbox relocation. `/login/passwordless` keeps its advisory
precheck for a faster `403`.

With the override gone, Develop resolves to:

- bypass `false` or absent: `@macro.com` addresses plus
  `DEVELOPMENT_SIGNUP_ALLOWLIST_JSON`; startup and the Doppler validator fail
  if that allowlist is missing or invalid.
- bypass `true`: every signup, as before.

Production and Local still allow every signup.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
