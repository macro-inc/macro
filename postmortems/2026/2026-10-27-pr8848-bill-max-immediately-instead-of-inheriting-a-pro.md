---
pr: 8848
title: "fix(billing): bill Max immediately instead of inheriting a Pro trial"
date: 2026-10-27
area: "billing"
crates:
  - "authentication_service"
  - "teams"
  - "web"
paths:
  - "apps/web/src/features/paywall/PaywallComponent.tsx"
  - "apps/web/src/features/settings/Billing.test.tsx"
  - "apps/web/src/features/settings/Billing.tsx"
  - "apps/web/src/features/settings/components/billing-plan-card.tsx"
  - "apps/web/src/features/settings/core/billing-state.ts"
  - "crates/teams/AGENTS.md"
  - "crates/teams/src/domain/customer_repo.rs"
  - "crates/teams/src/domain/team_service/test.rs"
  - "crates/teams/src/outbound/customer_repo.rs"
  - "crates/teams/src/outbound/customer_repo/test.rs"
  - "docs/agent-guide/login.md"
  - "docs/agent-guide/onboarding.md"
  - "docs/agent-guide/settings.md"
  - "services/authentication_service/AGENTS.md"
  - "services/authentication_service/src/outbound/subscription_checkout.rs"
  - "services/authentication_service/src/outbound/subscription_checkout/test.rs"
  - "services/authentication_service/src/outbound/subscription_plan.rs"
  - "services/authentication_service/src/service/subscription_plan.rs"
severity: user-facing
source: backfilled
---

# fix(billing): bill Max immediately instead of inheriting a Pro trial

[#8848](https://github.com/macro-inc/macro/pull/8848), merged 2026-10-27.

## Symptom

_not recorded_

## Root cause

The free trial is Pro only. Max checkout and a switch from a Pro trial were still able to leave a subscription `trialing` on the Max price, so those accounts were not charged up front. Max always requires payment immediately.

## Fix

```
Pro trial  --upgrade, or a team's first Max seat-->  trial_end=now
                                                      billing_cycle_anchor=now
                                                      invoice the new Max cycle today

Pro trial  --add or remove Pro seats-------------->  trial continues

Already trialing on Max  --any seat change-------->  trial continues to its end date

Max checkout with trial terms -------------------->  rejected, no Stripe session
```

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/settings/Billing.test.tsx`

## Prior art

_not recorded_
