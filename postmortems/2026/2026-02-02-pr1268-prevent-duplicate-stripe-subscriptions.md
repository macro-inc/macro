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
source: enriched
---

# fix: prevent duplicate stripe subscriptions

[#1268](https://github.com/macro-inc/macro/pull/1268), merged 2026-02-02.

## Symptom

A user could end up with multiple active subscriptions.

## Root cause

The checkout handler created sessions without checking existing active or trialing subscriptions. The webhook lacked duplicate handling and could revoke permissions when a duplicate ended.

## Fix

Return HTTP 409 from `create_checkout_session` when an active or trialing subscription already exists. In `stripe_webhook.rs`, keep the oldest active subscription, cancel newer duplicates, and preserve permissions while another active subscription exists.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
