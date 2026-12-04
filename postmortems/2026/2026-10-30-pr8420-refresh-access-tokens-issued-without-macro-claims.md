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
source: backfilled
---

# fix(auth): refresh access tokens issued without macro claims

[#8420](https://github.com/macro-inc/macro/pull/8420), merged 2026-10-30.

## Symptom

_not recorded_

## Root cause

authentication-service logs `unable to decode jwt` on `/jwt/refresh` for validly signed access tokens that have no `fusion_user_id` (about 570 a day). [#7901](https://github.com/macro-inc/macro/pull/7901) removed the raw token from that log; this PR fixes the cause of the 401.

FusionAuth issues these tokens itself. The `populate_macro_jwt` lambda calls `fetch('{{AUTH_SERVICE_URL}}/webhooks/user/jwt')` to add `fusion_user_id` and `macro_user_id`. FusionAuth's lambda `fetch` gives up after 2 s by default, and when a JWT populate lambda throws, FusionAuth logs an event and **still issues the JWT** with only the standard claims. Our refresh endpoint then failed to deserialize the Macro claims and returned 401. The web client treats a refresh 401 as definitive and sends the user to `/welcome`, so one slow webhook call during a refresh logs the user out.

Datadog matches this. One affected token was issued during the slowest successful prod refresh in 30 days (2,027 ms; p99 is 188 ms), with the time spent in the FusionAuth call. That browser's first failed refresh came exactly 15 minutes later.

## Fix

When the strict Macro validation fails for a reason other than expiry, the handler checks whether the token was still issued by FusionAuth for this application: the HS256 signature, `aud`, `iss` and `iat` are all required, and expiry is ignored. If it was, the handler refreshes it, which runs the populate lambda again. Anything else (wrong key, algorithm, audience or issuer; missing `aud` or `iss`; Macro API tokens) is still rejected without calling FusionAuth.

A claim-less token that FusionAuth issued less than 30 s ago gets 429 instead, without calling FusionAuth. While the lambda keeps failing, every refresh returns another claim-less token with a 200, which the web client never latches. Without the cooldown, every websocket reconnect attempt and every API 401 would become another FusionAuth refresh and lambda run. The client already treats a 429 from `/jwt/refresh` as transient, so it doesn't latch or log the user out. Stuck tokens issued long ago refresh immediately.

Security is unchanged. The refresh token is still validated by FusionAuth. FusionAuth's own `/api/jwt/refresh` accepts the same inputs. Every other decoder still requires the Macro claims.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `crates/macro_auth/src/middleware/decode_jwt/fusionauth_access_token_test.rs`

## Prior art

_not recorded_
