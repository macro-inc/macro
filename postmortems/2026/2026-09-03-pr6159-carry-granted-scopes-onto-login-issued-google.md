---
pr: 6159
title: "fix(fusionauth): carry granted scopes onto login-issued Google refresh tokens"
date: 2026-09-03
area: "fusionauth"
crates: []
paths:
  - "infra/stacks/fusionauth-instance/index.ts"
severity: internal
source: enriched
---

# fix(fusionauth): carry granted scopes onto login-issued Google refresh tokens

[#6159](https://github.com/macro-inc/macro/pull/6159), merged 2026-09-03.

## Symptom

Calendar sync could fail with HTTP 403 after a Google sign-in and leave the inbox requiring reauthentication.

## Root cause

The `google_gmail` provider forced a fresh offline grant on login without carrying forward previously granted calendar scopes.

## Fix

Add `include_granted_scopes=true` to the authorization URL in `infra/stacks/fusionauth-instance/index.ts`. New login tokens retain the earlier calendar permissions.

## How it was found

The PR body records affected inboxes in `reauth_required` and the provider's insufficient-permissions error.

## Prevention

No new regression test added.

## Prior art

None found.
