---
pr: 1132
title: "fix: add in missing env var"
date: 2026-01-22
area: "repo"
crates: []
paths:
  - "infra/stacks/authentication-service/index.ts"
severity: internal
source: enriched
---

# fix: add in missing env var

[#1132](https://github.com/macro-inc/macro/pull/1132), merged 2026-01-22.

## Symptom

Checkout used a test price ID when the authentication service lacked the expected setting.

## Root cause

The service definition in `infra/stacks/authentication-service/index.ts` did not supply `STRIPE_PREMIUM_PRICE_ID`, the setting checkout used to select its price.

## Fix

The stack resolves the secret version for `STRIPE_PRICE_ID_KEY`. It supplies that secret reference to the authentication service under `STRIPE_PREMIUM_PRICE_ID`.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#437](https://github.com/macro-inc/macro/pull/437): Earlier checkout fix that removed a hard-coded test price ID.
