---
pr: 4916
title: "fix(analytics): use macro user id as PostHog distinct id for Stripe e\u2026"
date: 2026-07-16
area: "analytics"
crates:
  - "authentication_service"
paths:
  - "services/authentication_service/src/api/webhooks/user/stripe_webhook.rs"
severity: user-facing
source: enriched
---

# fix(analytics): use macro user id as PostHog distinct id for Stripe e…

[#4916](https://github.com/macro-inc/macro/pull/4916), merged 2026-07-16.

## Symptom

Subscription creation and cancellation events appeared on analytics profiles disconnected from in-app activity, disrupting funnel and revenue analysis.

## Root cause

`track_stripe_subscription` in `stripe_webhook.rs` used the bare billing email as the distinct ID while the app used a canonical account ID.

## Fix

Convert the billing email with `MacroUserIdStr::try_from_email` before sending analytics events. Log a warning and fall back to the email if conversion fails.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
