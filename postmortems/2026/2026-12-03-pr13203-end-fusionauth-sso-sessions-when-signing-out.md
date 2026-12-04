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
source: backfilled
---

# fix(auth): end FusionAuth SSO sessions when signing out

[#13203](https://github.com/macro-inc/macro/pull/13203), merged 2026-12-03.

## Symptom

_not recorded_

## Root cause

The native apps sign in through a system browser (Custom Tabs on Android, the
default browser on desktop, `ASWebAuthenticationSession` on iOS). Signing out
did not end the FusionAuth SSO session behind that browser's `fusionauth.sso`
cookie: `POST /logout` called FusionAuth's `/oauth2/logout` from the server,
which has no browser cookie and ends nothing. So the next sign-in in that
browser quietly signed the previous account in again.

On iOS this is why the sign-in sheet is ephemeral today, which costs people
their Safari Google, GitHub or Microsoft session at every sign-in. This change
removes that reason; #13208, stacked on it, makes the sheet share Safari's
cookies (MACRO-7090).

Sign-out also used a plain fetch, so with an expired access token (they last
an hour) the server answered 401 and ended nothing.

## Fix

FusionAuth keeps each SSO session as a refresh token with no `applicationId`.
Revoking that token by id makes the next `/oauth2/authorize` ask who to sign in
as (an `idp_hint` sends the person to the provider again), while the
application refresh tokens that keep each device signed in to Macro still work.

```
POST /logout (this device)
  ├─ expire access + refresh cookies       (always, even if FusionAuth is down)
  └─ GET  /api/jwt/refresh?userId=         the user's refresh tokens
       └─ DELETE /api/jwt/refresh/{id}     only those with no applicationId (SSO)
                                           application refresh tokens are left alone
  (the GET and the DELETEs share one 10-second deadline)
```

Checked against a standalone FusionAuth 1.69.4: with the SSO cookie,
`/oauth2/authorize` returned a code straight away (with or without
`idp_hint`); after the SSO token was deleted by id it showed the login form,
or redirected to the identity provider with `idp_hint`; the application
refresh token still refreshed through both `/oauth2/token` and
`/api/jwt/refresh`.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/service-clients/service-auth/client.test.ts`

## Prior art

_not recorded_
