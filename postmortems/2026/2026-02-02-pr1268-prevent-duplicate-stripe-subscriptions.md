---
pr: 1268
title: "fix: prevent duplicate stripe subscriptions"
date: 2026-02-02
area: "repo"
crates: []
paths:
  - "js/app/packages/service-clients/service-auth/generated/client.ts"
  - "js/app/packages/service-clients/service-auth/openapi.json"
  - "rust/cloud-storage/authentication_service/src/api/user/stripe.rs"
  - "rust/cloud-storage/authentication_service/src/api/webhooks/user/stripe_webhook.rs"
severity: user-facing
source: backfilled
---

# fix: prevent duplicate stripe subscriptions

[#1268](https://github.com/macro-inc/macro/pull/1268), merged 2026-02-02.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

- Add subscription check in create_checkout_session to reject if user already has active subscription
- Cancel duplicate subscriptions in webhook handler, keeping the oldest one
- Skip permission revocation when deleting duplicate subscription if another active subscription exists

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
