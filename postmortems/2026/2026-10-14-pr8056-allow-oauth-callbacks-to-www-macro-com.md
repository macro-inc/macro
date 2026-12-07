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
source: enriched
---

# fix(auth): allow OAuth callbacks to www.macro.com

[#8056](https://github.com/macro-inc/macro/pull/8056), merged 2026-10-14.

## Symptom

Connecting Gmail or Calendar from the www production host could fail with an error that
the original URL was disallowed.

## Root cause

`is_allowed_original_url` matched the apex production host but omitted the exact www
host used in the callback.

## Fix

`services/authentication_service/src/api/login/sso.rs` adds the HTTPS www host to the
shared redirect allowlist. The OAuth callback and SSO paths use that validator.

## How it was found

_not recorded_

## Prevention

`services/authentication_service/src/api/oauth2/test.rs` and
`src/api/login/sso/tests.rs` cover accepted callback destinations, raw and encoded
input, and rejected HTTP or lookalike hosts.

## Prior art

- [#5108](https://github.com/macro-inc/macro/pull/5108): Adds the original URL allowlist.
- [#5568](https://github.com/macro-inc/macro/pull/5568): Also validates the original URL before redirecting.
