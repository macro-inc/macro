---
pr: 2524
title: "fix(stripe): support unknown stripe subscriptions mapping to haiku by default"
date: 2026-04-13
area: "stripe"
crates: []
paths:
  - "rust/cloud-storage/authentication_service/src/api/webhooks/user/stripe_webhook.rs"
severity: user-facing
source: enriched
---

# fix(stripe): support unknown stripe subscriptions mapping to haiku by default

[#2524](https://github.com/macro-inc/macro/pull/2524), merged 2026-04-13.

## Symptom

The subscription webhook failed on an unrecognized price ID.

## Root cause

`handle_customer_subscription_event` in `stripe_webhook.rs` returned an unsupported-price error from the fallback arm.

## Fix

Log a warning and return `ProductTier::Haiku` for an unknown price ID. The handler can continue with the fallback tier.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
