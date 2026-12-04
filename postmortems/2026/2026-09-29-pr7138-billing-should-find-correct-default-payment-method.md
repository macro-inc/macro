---
pr: 7138
title: "fix(ai): billing should find correct default payment method"
date: 2026-09-29
area: "ai"
crates:
  - "ai_billing"
paths:
  - "Cargo.lock"
  - "crates/ai_billing/Cargo.toml"
  - "crates/ai_billing/src/domain.rs"
  - "crates/ai_billing/src/domain/models.rs"
  - "crates/ai_billing/src/domain/ports.rs"
  - "crates/ai_billing/src/domain/service.rs"
  - "crates/ai_billing/src/domain/service/test.rs"
  - "crates/ai_billing/src/outbound/stripe_gateway.rs"
  - "crates/ai_billing/src/outbound/stripe_gateway/test.rs"
severity: user-facing
source: enriched
---

# fix(ai): billing should find correct default payment method

[#7138](https://github.com/macro-inc/macro/pull/7138), merged 2026-09-29.

## Symptom

AI overage billing could select the wrong payment method for a payer with both team and personal subscriptions.

## Root cause

The charge path lacked a funding subscription scope, so it could not isolate the relevant subscription's default method.

## Fix

Introduce `SubscriptionScope` in `crates/ai_billing/src/domain/models.rs` and carry it from the entitlement into charge creation. Resolve the method against the matching subscription in the Stripe gateway and honor stored invoice scope on collection.

## How it was found

_not recorded_

## Prevention

Cover personal and team scopes in `crates/ai_billing/src/domain/service/test.rs` and payment selection in `crates/ai_billing/src/outbound/stripe_gateway/test.rs`.

## Prior art

None found.
