---
pr: 5568
title: "fix(auth): validate original url in redirect"
date: 2026-08-11
area: "auth"
crates:
  - "authentication_service"
paths:
  - "services/authentication_service/src/api/login/sso.rs"
  - "services/authentication_service/src/api/login/sso/tests.rs"
  - "services/authentication_service/src/api/oauth/oauth_redirect.rs"
  - "services/authentication_service/src/api/oauth/oauth_redirect/tests.rs"
severity: user-facing
source: enriched
---

# fix(auth): validate original url in redirect

[#5568](https://github.com/macro-inc/macro/pull/5568), merged 2026-08-11.

## Symptom

_not recorded_

## Root cause

The OAuth redirect handler did not apply the shared original-URL allowlist to a return URL restored from stored state.

## Fix

`oauth_redirect.rs` checks the original URL against the SSO allowlist before continuing. The SSO code redacts sensitive URL components before logging.

## How it was found

_not recorded_

## Prevention

`services/authentication_service/src/api/oauth/oauth_redirect/tests.rs` covers rejecting disallowed return URLs without side effects and accepting the app scheme. `services/authentication_service/src/api/login/sso/tests.rs` checks URL log redaction.

## Prior art

None found.
