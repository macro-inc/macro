---
pr: 5547
title: "fix desktop app login"
date: 2026-08-10
area: "unknown"
crates:
  - "authentication_service"
paths:
  - "services/authentication_service/src/api/login/sso.rs"
severity: user-facing
source: enriched
---

# fix desktop app login

[#5547](https://github.com/macro-inc/macro/pull/5547), merged 2026-08-10.

## Symptom

Desktop SSO rejected the return target for the welcome screen.

## Root cause

The custom-scheme branch in `authentication_service/src/api/login/sso.rs` allowed only the login host.

## Fix

The allowlist accepts the `welcome` host alongside `login`. The desktop frontend's new target passes the check.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#5108](https://github.com/macro-inc/macro/pull/5108): Introduced the return-URL allowlist being updated.
