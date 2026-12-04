---
pr: 1107
title: "fix(subscription): Invalidate user info after trial signup"
date: 2026-01-21
area: "subscription"
crates: []
paths:
  - "js/app/packages/app/component/Root.tsx"
severity: user-facing
source: backfilled
---

# fix(subscription): Invalidate user info after trial signup

[#1107](https://github.com/macro-inc/macro/pull/1107), merged 2026-01-21.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

After completing trial signup via Stripe, the subscription panel UI wasn't updating to reflect the new trial status. Added invalidateUserInfo() call when subscriptionSuccess=true to trigger a query refetch and update the UI with current subscription state.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
