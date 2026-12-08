---
pr: 1133
title: "fix: stripe premium price id secret string"
date: 2026-01-22
area: "repo"
crates: []
paths:
  - "infra/stacks/authentication-service/index.ts"
severity: internal
source: enriched
---

# fix: stripe premium price id secret string

[#1133](https://github.com/macro-inc/macro/pull/1133), merged 2026-01-22.

## Symptom

The authentication stack resolved the premium price ID to a Secrets Manager ARN.

## Root cause

`STRIPE_PREMIUM_PRICE_ID` selected the ARN field from the fetched secret version.

## Fix

`infra/stacks/authentication-service/index.ts` reads the secret version's `secretString`
for the premium price ID. That supplies the configured price ID value.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#437](https://github.com/macro-inc/macro/pull/437): Also changes the stack's source for the payment price ID.
