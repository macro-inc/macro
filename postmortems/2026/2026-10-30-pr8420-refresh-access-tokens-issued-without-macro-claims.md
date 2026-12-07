---
pr: 8420
title: "fix(auth): refresh access tokens issued without macro claims"
date: 2026-10-30
area: "auth"
crates:
  - "authentication_service"
  - "macro_auth"
  - "sdk"
  - "sdk-docs"
  - "web"
paths:
  - "apps/web/src/lib/service-clients/service-auth/openapi.json"
  - "crates/macro_auth/src/middleware/decode_jwt.rs"
  - "crates/macro_auth/src/middleware/decode_jwt/fusionauth_access_token_test.rs"
  - "packages/sdk-docs/reference/generated/auth/types.gen/type-aliases/RefreshErrors.md"
  - "packages/sdk/generated/auth/types.gen.ts"
  - "packages/sdk/specs/auth.json"
  - "services/authentication_service/AGENTS.md"
  - "services/authentication_service/Cargo.toml"
  - "services/authentication_service/src/api/jwt/refresh.rs"
  - "services/authentication_service/src/api/jwt/refresh/test.rs"
severity: user-facing
source: enriched
---

# fix(auth): refresh access tokens issued without macro claims

[#8420](https://github.com/macro-inc/macro/pull/8420), merged 2026-10-30.

## Symptom

Refreshing a validly signed access token without app-specific claims returned 401.

## Root cause

The identity provider could issue its default token when claim population timed out or failed. The refresh handler decoded it as though the extra claims were mandatory.

## Fix

The refresh path accepts a separately validated provider token when app claims are missing and applies a minimum age before retrying. The regular token path continues to validate app claims.

## How it was found

Authentication logs showed recurring JWT decode errors on the refresh endpoint for validly signed tokens missing claims.

## Prevention

`crates/macro_auth/src/middleware/decode_jwt/fusionauth_access_token_test.rs` and `services/authentication_service/src/api/jwt/refresh/test.rs` cover token validation and refresh behavior.

## Prior art

- [#7901](https://github.com/macro-inc/macro/pull/7901): removed sensitive token contents from logs for this refresh failure.
