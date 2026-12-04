---
pr: 4389
title: "fix(stripe): handle all stripe subscription statuses for team subscription"
date: 2026-06-30
area: "stripe"
crates: []
paths:
  - "rust/cloud-storage/authentication_service/src/api/webhooks/user/stripe_webhook.rs"
severity: user-facing
source: enriched
---

# fix(stripe): handle all stripe subscription statuses for team subscription

[#4389](https://github.com/macro-inc/macro/pull/4389), merged 2026-06-30.

## Symptom

_not recorded_

## Root cause

The team branch in `handle_team_subscription_event` did not classify `trialing`, `incomplete`, or `incomplete_expired`.

## Fix

Handle `trialing` alongside `active` in `stripe_webhook.rs`. Route incomplete and expired incomplete states to the inactive subscription branch.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#2430](https://github.com/macro-inc/macro/pull/2430): Previously addressed the webhook's handling of the incomplete subscription status.
