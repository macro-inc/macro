---
pr: 13203
title: "fix(auth): end FusionAuth SSO sessions when signing out"
date: 2026-12-03
area: "auth"
crates:
  - "authentication_service"
  - "fusionauth"
  - "sdk"
  - "web"
paths:
  - "apps/web/src/lib/service-clients/service-auth/client.test.ts"
  - "apps/web/src/lib/service-clients/service-auth/client.ts"
  - "apps/web/src/lib/service-clients/service-auth/generated/client.ts"
  - "apps/web/src/lib/service-clients/service-auth/openapi.json"
  - "crates/fusionauth/AGENTS.md"
  - "crates/fusionauth/src/jwt.rs"
  - "crates/fusionauth/src/jwt/sso.rs"
  - "crates/fusionauth/src/jwt/test.rs"
  - "packages/sdk/generated/auth/sdk.gen.ts"
  - "packages/sdk/specs/auth.json"
  - "services/authentication_service/AGENTS.md"
  - "services/authentication_service/src/api/logout.rs"
  - "services/authentication_service/src/api/logout/test.rs"
severity: user-facing
source: enriched
---

# fix(auth): end FusionAuth SSO sessions when signing out

[#13203](https://github.com/macro-inc/macro/pull/13203), merged 2026-12-03.

## Symptom

After signing out of a native app, signing in again could silently select the same account. A logout with an expired access token could also return 401.

## Root cause

The server called the browser logout route without the browser's SSO cookie. The web client used a logout request that did not refresh expired authentication.

## Fix

`POST /logout` uses `FusionAuthClient::end_sso_sessions` to end the user's browser SSO sessions by ID. The web auth client sends logout through `fetchWithAuth`.

## How it was found

_not recorded_

## Prevention

`services/authentication_service/src/api/logout/test.rs`, `crates/fusionauth/src/jwt/test.rs`, and `apps/web/src/lib/service-clients/service-auth/client.test.ts` cover session logout behavior.

## Prior art

None found.
