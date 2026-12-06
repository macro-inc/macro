---
pr: 10936
title: "fix(xtask): give the local STRIPE_PRICE_ID stub a real price id shape"
date: 2026-11-18
area: "xtask"
crates: []
paths:
  - "Cargo.lock"
  - "tooling/xtask/crates/xtask_local/Cargo.toml"
  - "tooling/xtask/crates/xtask_local/src/local/local_env/test.rs"
severity: user-facing
source: enriched
---

# fix(xtask): give the local STRIPE_PRICE_ID stub a real price id shape

[#10936](https://github.com/macro-inc/macro/pull/10936), merged 2026-11-18.

## Symptom

The authentication service could exit on startup in a local stack.

## Root cause

 `configured_price_id` validates provider price IDs, but the local `STRIPE_PRICE_ID`
stub did not have the required prefix and format.

## Fix

`tooling/xtask/crates/xtask_local/src/local/local_env.rs` uses a format-compatible local
price ID. The auth service can load the stub under its existing validator.

## How it was found

A local startup exposed the configuration rejection.

## Prevention

`tooling/xtask/crates/xtask_local/src/local/local_env/test.rs` checks all local Stripe
price ID stubs against the auth service format.

## Prior art

None found.
