---
pr: 9801
title: "fix(auth): answer 403 for Google policy-blocked grants"
date: 2026-11-05
area: "auth"
crates:
  - "authentication_service"
  - "fusionauth"
paths:
  - "Cargo.lock"
  - "crates/fusionauth/Cargo.toml"
  - "crates/fusionauth/src/error.rs"
  - "crates/fusionauth/src/google/oauth.rs"
  - "crates/fusionauth/src/google/oauth/test.rs"
  - "services/authentication_service/AGENTS.md"
  - "services/authentication_service/src/api/internal/google_access_token.rs"
  - "services/authentication_service/src/api/internal/google_access_token/test.rs"
severity: user-facing
source: backfilled
---

# fix(auth): answer 403 for Google policy-blocked grants

[#9801](https://github.com/macro-inc/macro/pull/9801), merged 2026-11-05.

## Symptom

_not recorded_

## Root cause

Alert 721 (authentication-service HTTP 5xx regression) fired with no recent deploy. Nearly all of the token errors came from a Google Workspace account whose admin has not approved Macro. For that account, Google's token endpoint answers `400 {"error": "access_not_configured", ...}`. The refresh client only recognized `invalid_grant`, so this response fell through to `FusionAuthClientError::Generic`, and `GET /internal/google_access_token` answered 500. The email and calendar callers treat a 500 as transient and keep retrying, which kept the server-errors monitor tripped.

This follows the same principle as the MCP `invalid_grant` change: an expected OAuth refusal is not a server error. It covers a different code path and is shipped separately.

## Fix

```
Google 400 error=access_not_configured | admin_policy_enforced | access_denied
  -> FusionAuthClientError::GrantBlocked { reason }    (was Generic)
  -> /internal/google_access_token 403                  (was 500)
  -> AuthServiceClientError::Forbidden
  -> email: MarkReauth / ReauthRequired; calendar: AuthRequired (no hot retry)
```

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
