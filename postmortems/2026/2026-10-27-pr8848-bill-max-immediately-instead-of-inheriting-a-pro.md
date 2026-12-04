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
source: enriched
---

# fix(billing): bill Max immediately instead of inheriting a Pro trial

[#8848](https://github.com/macro-inc/macro/pull/8848), merged 2026-10-27.

## Symptom

A Max checkout or Pro trial upgrade could leave the subscription trialing and skip the immediate charge.

## Root cause

Checkout accepted trial terms for Max and subscription price changes could retain the Pro trial when adding Max.

## Fix

Reject Max trial checkout. End the trial and bill immediately on a personal Pro trial upgrade or the first Max team seat, and reflect that charge in billing and the paywall.

## How it was found

_not recorded_

## Prevention

Add checkout and team transition tests in `subscription_checkout/test.rs`, `team_service/test.rs`, and `customer_repo/test.rs`, with copy coverage in `Billing.test.tsx`.

## Prior art

None found.
