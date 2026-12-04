---
pr: 4965
title: "fix(analytics): fire Meta CompleteRegistration server-side via Conversions API"
date: 2026-07-17
area: "analytics"
crates:
  - "authentication_service"
  - "web"
paths:
  - "apps/web/src/lib/analytics/analytics.ts"
  - "apps/web/src/lib/analytics/signupCompletion.ts"
  - "services/authentication_service/src/api/webhooks/user/create_user_webhook.rs"
severity: user-facing
source: backfilled
---

# fix(analytics): fire Meta CompleteRegistration server-side via Conversions API

[#4965](https://github.com/macro-inc/macro/pull/4965), merged 2026-07-17.

## Symptom

Meta ad campaigns optimize on the `CompleteRegistration` pixel event, but it only fires when a fresh account later loads the web app with the `signed_up=true` redirect marker. Only ~10 of ~60 daily signups ever do (the just-signed-up Redis marker can lose the race with the auth callback, and many signups never return to the browser). Once ad spend scaled (~3x on July 14), reported cost-per-registration exploded while actual signups hit an all-time high — Meta simply cannot see most conversions, and its delivery optimization starves.

## Root cause

_not recorded_

## Fix

- **Server-side conversion (authoritative):** the FusionAuth create-user webhook now fires `CompleteRegistration` via the Meta Conversions API for every account creation, matching on hashed email + registration IP. Reuses the existing `analytics_client` Meta provider (already configured in this service for cal.com Lead events). Fire-and-forget: a Meta API failure never blocks signup.
- **Browser/server dedup:** the browser keeps firing the same event when the redirect marker does arrive, now with a shared `signup:{user_id}` event id — Meta counts the pair once and merges in the click-id cookies (`_fbc`/`_fbp`) only the browser holds.
- `trackMeta` gains an optional `options.eventID` param (no behavior change for other call sites).

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
