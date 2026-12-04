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
source: backfilled
---

# fix(analytics): use macro user id as PostHog distinct id for Stripe e…

[#4916](https://github.com/macro-inc/macro/pull/4916), merged 2026-07-16.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

…vents

The Stripe webhook sent subscription_created/subscription_canceled to PostHog keyed by bare email, while the app identifies users with the "macro|{email}" id. This left every subscription event on an orphaned person profile with no other activity, breaking signup-to-purchase funnels and revenue-per-user analysis.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
