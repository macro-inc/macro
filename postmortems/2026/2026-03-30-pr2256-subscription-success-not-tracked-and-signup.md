---
pr: 2256
title: "fix(analytics): subscription success not tracked and signup events not sent to all providers"
date: 2026-03-30
area: "analytics"
crates: []
paths:
  - "js/app/packages/app/component/Root.tsx"
  - "js/app/packages/app/component/auth/LoginOptions.tsx"
  - "js/app/packages/app/lib/analytics/analytics.ts"
  - "js/app/packages/app/lib/analytics/index.ts"
severity: user-facing
source: enriched
---

# fix(analytics): subscription success not tracked and signup events not sent to all providers

[#2256](https://github.com/macro-inc/macro/pull/2256), merged 2026-03-30.

## Symptom

Analytics missed successful subscriptions and did not send every signup event to all configured providers.

## Root cause

`Root.tsx` used the older subscription tracking call, and `LoginOptions.tsx` did not pass an explicit provider list.

## Fix

`Root.tsx` sends `subscription_success` through `useAnalytics`. `LoginOptions` sends signup to all three configured providers and selects one provider for login.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
