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
source: enriched
---

# fix(analytics): fire Meta CompleteRegistration server-side via Conversions API

[#4965](https://github.com/macro-inc/macro/pull/4965), merged 2026-07-17.

## Symptom

Registration conversion analytics counted about 10 of roughly 60 daily account creations.

## Root cause

The browser pixel depended on a signup redirect marker and a later web app visit. The marker could race with the auth callback, and some users never returned to the browser.

## Fix

Send `CompleteRegistration` from the account-creation webhook through the conversions client. Add an optional event ID to `trackMeta` and use the same signup event ID in the browser so the conversion provider can deduplicate the two events.

## How it was found

The PR body compares browser conversion volume with server-side signup volume.

## Prevention

No new regression test added.

## Prior art

None found.
