---
pr: 8164
title: "fix(billing): restore paid Pro signup and guard duplicate checkout"
date: 2026-10-16
area: "billing"
crates:
  - "authentication_service"
  - "sdk"
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/billing-lab/create-billing-lab.ts"
  - "apps/web/src/features/onboarding/browser-test/onboarding.browser.e2e.ts"
  - "apps/web/src/features/onboarding/components/plan-comparison.tsx"
  - "apps/web/src/features/onboarding/context/onboarding-context.tsx"
  - "apps/web/src/features/onboarding/create-app-onboarding-context.ts"
  - "apps/web/src/features/onboarding/queries/loadable-query.test.ts"
  - "apps/web/src/features/onboarding/queries/loadable-query.ts"
  - "apps/web/src/features/onboarding/tests/fake-onboarding-context.ts"
  - "apps/web/src/features/onboarding/views/plan-comparison-view.tsx"
  - "apps/web/src/features/onboarding/views/plan-step.test.tsx"
  - "apps/web/src/features/onboarding/views/plan-step.tsx"
  - "apps/web/src/features/paywall/PaywallComponent.tsx"
  - "apps/web/src/features/settings/Billing.test.tsx"
  - "apps/web/src/features/settings/Billing.tsx"
  - "apps/web/src/features/settings/components/billing-plan-card.test.tsx"
  - "apps/web/src/features/settings/components/billing-plan-card.tsx"
  - "apps/web/src/features/settings/components/billing-settings-view.tsx"
  - "apps/web/src/features/settings/context/billing-context.ts"
  - "apps/web/src/features/settings/core/billing-state.test.ts"
  - "apps/web/src/features/settings/core/billing-state.ts"
  - "apps/web/src/features/settings/views/billing-preview.tsx"
  - "apps/web/src/features/settings/views/billing-settings.tsx"
  - "apps/web/src/lib/queries/auth/index.ts"
  - "apps/web/src/lib/queries/auth/keys.ts"
  - "apps/web/src/lib/queries/auth/stripe-checkout.test.tsx"
  - "apps/web/src/lib/queries/auth/stripe-checkout.ts"
  - "apps/web/src/lib/service-clients/service-auth/client.test.ts"
  - "apps/web/src/lib/service-clients/service-auth/client.ts"
  - "apps/web/src/lib/service-clients/service-auth/generated/client.ts"
  - "apps/web/src/lib/service-clients/service-auth/generated/schemas/index.ts"
  - "apps/web/src/lib/service-clients/service-auth/generated/schemas/trialEligibility.ts"
  - "apps/web/src/lib/service-clients/service-auth/openapi.json"
  - "apps/web/src/lib/service-clients/service-stripe/checkout.integration.test.ts"
  - "docs/agent-guide/login.md"
  - "docs/agent-guide/media/billing/returning-customer.png"
  - "docs/agent-guide/media/billing/subscription-recovery.png"
  - "docs/agent-guide/onboarding.md"
  - "docs/agent-guide/settings.md"
  - "packages/sdk/generated/auth/index.ts"
  - "packages/sdk/generated/auth/sdk.gen.ts"
  - "packages/sdk/generated/auth/types.gen.ts"
  - "packages/sdk/specs/auth.json"
  - "packages/sdk/src/coverage/skipped.ts"
  - "services/authentication_service/AGENTS.md"
  - "services/authentication_service/src/api/swagger.rs"
  - "services/authentication_service/src/api/user.rs"
  - "services/authentication_service/src/api/user/stripe/mod.rs"
  - "services/authentication_service/src/api/user/stripe/shared.rs"
  - "services/authentication_service/src/api/user/stripe/trial_eligibility.rs"
  - "services/authentication_service/src/outbound/subscription_checkout.rs"
  - "services/authentication_service/src/outbound/subscription_checkout/test.rs"
  - "services/authentication_service/src/outbound/subscription_checkout/test/concurrency.rs"
  - "services/authentication_service/src/service/subscription_checkout.rs"
  - "services/authentication_service/src/service/subscription_checkout/test.rs"
severity: user-facing
source: backfilled
---

# fix(billing): restore paid Pro signup and guard duplicate checkout

[#8164](https://github.com/macro-inc/macro/pull/8164), merged 2026-10-16.

## Symptom

_not recorded_

## Root cause

Returning customers with canceled or expired subscriptions were shown a free Pro trial and sent `onboardingTrial: true`. The server correctly rejected the repeat trial with HTTP 409, preventing an ordinary paid signup.

The billing audit also found that recoverable subscriptions could be replaced and simultaneous paid checkout requests could leave multiple payable links.

## Fix

The authenticated eligibility endpoint and checkout share subscription-history policy. The UI offers a trial only after confirmation, offers paid checkout to returning customers with terminal subscription history, and opens management for an existing subscription.

```text
No subscription history       → eligible Pro trial
Canceled / incomplete-expired → paid checkout
Any nonterminal subscription  → manage existing subscription
```

Checkout uses a customer-wide Stripe idempotency generation across Pro, Max, and trial terms. Matching open offers are reused; obsolete links must expire before replacement. History is revalidated, and a replayed session is checked before redirecting. Ambiguous provider failures keep the same key to avoid duplicate charges.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/onboarding/browser-test/onboarding.browser.e2e.ts`
- `apps/web/src/features/onboarding/queries/loadable-query.test.ts`
- `apps/web/src/features/onboarding/tests/fake-onboarding-context.ts`
- `apps/web/src/features/onboarding/views/plan-step.test.tsx`
- `apps/web/src/features/settings/Billing.test.tsx`
- `apps/web/src/features/settings/components/billing-plan-card.test.tsx`
- `apps/web/src/features/settings/core/billing-state.test.ts`
- `apps/web/src/lib/queries/auth/stripe-checkout.test.tsx`
- `apps/web/src/lib/service-clients/service-auth/client.test.ts`
- `apps/web/src/lib/service-clients/service-stripe/checkout.integration.test.ts`

## Prior art

_not recorded_
