---
pr: 6159
title: "fix(fusionauth): carry granted scopes onto login-issued Google refresh tokens"
date: 2026-09-03
area: "fusionauth"
crates: []
paths:
  - "infra/stacks/fusionauth-instance/index.ts"
severity: internal
source: backfilled
---

# fix(fusionauth): carry granted scopes onto login-issued Google refresh tokens

[#6159](https://github.com/macro-inc/macro/pull/6159), merged 2026-09-03.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Google logins through the `google_gmail` IdP force `prompt=consent&access_type=offline`, so every sign-in hands FusionAuth a fresh gmail-only refresh token and calendar sync dies on the next poll with 403 `insufficientPermissions` (11 prod accounts are stuck in `reauth_required` this way). `include_granted_scopes=true` keeps the calendar scopes granted through `/link/gmail` on the login-issued token.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
