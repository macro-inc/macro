---
pr: 3452
title: "fix(stripe): webhook for new price id"
date: 2026-05-21
area: "stripe"
crates: []
paths:
  - "rust/cloud-storage/authentication_service/src/api/webhooks/user/stripe_webhook.rs"
severity: user-facing
source: enriched
---

# fix(stripe): webhook for new price id

[#3452](https://github.com/macro-inc/macro/pull/3452), merged 2026-05-21.

## Symptom

A subscription event with a new price ID was assigned the legacy fallback tier.

## Root cause

`handle_customer_subscription_event` in `stripe_webhook.rs` matched only legacy price IDs and assigned `ProductTier::Haiku` to unmatched prices.

## Fix

Replace the legacy price-to-tier match with `ProductTier::Opus`. Subscription events handled by this path now receive that tier.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
