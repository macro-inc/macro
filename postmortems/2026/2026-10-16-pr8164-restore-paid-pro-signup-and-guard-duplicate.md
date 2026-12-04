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
source: enriched
---

# fix(billing): restore paid Pro signup and guard duplicate checkout

[#8164](https://github.com/macro-inc/macro/pull/8164), merged 2026-10-16.

## Symptom

Returning subscribers could see a trial offer that failed with HTTP 409 instead of being able to buy a paid plan. Simultaneous checkout requests could leave multiple payable links.

## Root cause

The UI inferred trial eligibility without using the backend's subscription history policy, and checkout creation lacked a shared customer generation across offer terms.

## Fix

The paywall, Billing, and onboarding use confirmed eligibility to offer a trial, paid checkout, or existing subscription management. The authentication service's subscription checkout shares that policy and uses a customer-wide idempotency generation to reuse valid links and retire obsolete ones.

## How it was found

A billing audit found that recoverable subscriptions could be replaced and concurrent requests could leave more than one payable link.

## Prevention

`services/authentication_service/src/outbound/subscription_checkout/test/concurrency.rs` covers competing checkout requests. The checkout service tests and web onboarding and Billing tests cover offer and eligibility handling.

## Prior art

None found.
