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
source: backfilled
---

# fix(xtask): give the local STRIPE_PRICE_ID stub a real price id shape

[#10936](https://github.com/macro-inc/macro/pull/10936), merged 2026-11-18.

## Symptom

_not recorded_

## Root cause

authentication_service rejects any Stripe price id that does not match `^price_[A-Za-z0-9_]{1,64}$` when it loads its config (`config::configured_price_id`). The local `STRIPE_PRICE_ID` boot stub was `local-stripe-price`, so authentication_service crashed on start in `run_local`.

## Fix

- `xtask_local` `local_env.rs`: the stub is now `price_local`.
- `local_env/test.rs`: a test asserts every `STRIPE_*PRICE_ID` stub matches the same pattern, so a new stub can't regress it. It failed on the old value.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
