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
source: enriched
---

# fix(auth): answer 403 for Google policy-blocked grants

[#9801](https://github.com/macro-inc/macro/pull/9801), merged 2026-11-05.

## Symptom

A policy-blocked Google token refresh returned 500 and kept being retried by calendar and email callers.

## Root cause

The refresh client recognized `invalid_grant` but mapped `access_not_configured` to a generic failure. The internal token endpoint treated it as a server error.

## Fix

Add a blocked-grant error in `fusionauth/src/error.rs` and classify provider policy refusals in `oauth.rs`. Return 403 from `google_access_token.rs` for that category.

## How it was found

The authentication 5xx regression alert and token response logs identified repeated policy denials.

## Prevention

Add policy classification coverage in the FusionAuth OAuth tests and response mapping coverage in the authentication token handler tests.

## Prior art

None found.
