---
pr: 2430
title: "fix: stripe webhook not processing incomplete status transitions"
date: 2026-04-07
area: "repo"
crates: []
paths:
  - "rust/cloud-storage/Cargo.lock"
  - "rust/cloud-storage/authentication_service/Cargo.toml"
  - "rust/cloud-storage/authentication_service/src/api/webhooks/user/stripe_webhook.rs"
severity: user-facing
source: enriched
---

# fix: stripe webhook not processing incomplete status transitions

[#2430](https://github.com/macro-inc/macro/pull/2430), merged 2026-04-07.

## Symptom

The Stripe webhook missed subscription activations that transitioned from incomplete.

## Root cause

The webhook in `authentication_service/src/api/webhooks/user/stripe_webhook.rs` did not use the prior status from `previous_attributes` to recognize activation on a subscription update.

## Fix

The handler extracts the previous status from the event JSON. It checks subscription updates for transitions from incomplete to active or trialing so they can follow the activation path.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
