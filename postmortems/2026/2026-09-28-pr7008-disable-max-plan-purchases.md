---
pr: 7008
title: "fix(billing): disable Max plan purchases"
date: 2026-09-28
area: "billing"
crates:
  - "ai_billing"
  - "authentication_service"
  - "docs"
  - "sdk"
  - "teams"
  - "web"
paths:
  - "apps/docs/account/billing.mdx"
  - "apps/docs/product/agents.mdx"
  - "apps/web/src/features/paywall/AiUsageLimitDialog.tsx"
  - "apps/web/src/features/paywall/plans.test.ts"
  - "apps/web/src/features/paywall/plans.ts"
  - "apps/web/src/features/settings/AiUsage.tsx"
  - "apps/web/src/features/settings/Billing.test.tsx"
  - "apps/web/src/features/settings/Billing.tsx"
  - "apps/web/src/features/settings/Team.tsx"
  - "apps/web/src/features/setup/flow/PlanStep.tsx"
  - "apps/web/src/lib/service-clients/service-auth/generated/schemas/planCatalogResponse.ts"
  - "apps/web/src/lib/service-clients/service-auth/openapi.json"
  - "crates/ai_billing/src/domain/models.rs"
  - "crates/ai_billing/src/inbound/axum_router.rs"
  - "crates/ai_billing/src/inbound/axum_router/test.rs"
  - "crates/teams/src/domain/model.rs"
  - "crates/teams/src/domain/team_service.rs"
  - "crates/teams/src/domain/team_service/test.rs"
  - "docs/AGENT_GUIDE/ai-chat.md"
  - "docs/AGENT_GUIDE/surfaces.md"
  - "packages/sdk/generated/auth/types.gen.ts"
  - "packages/sdk/specs/auth.json"
  - "services/authentication_service/src/api/user/stripe/change_plan.rs"
  - "services/authentication_service/src/api/user/stripe/create_checkout_session_v2.rs"
  - "services/authentication_service/src/api/user/stripe/shared.rs"
  - "services/authentication_service/src/api/user/stripe/shared/test.rs"
severity: user-facing
source: enriched
---

# fix(billing): disable Max plan purchases

[#7008](https://github.com/macro-inc/macro/pull/7008), merged 2026-09-28.

## Symptom

The Max plan was available for new subscriptions.

## Root cause

_not recorded_

## Fix

Remove Max purchase options from the web paywall and billing surfaces. Update the checkout and plan-change handlers and their shared billing policy, along with customer billing documentation.

## How it was found

_not recorded_

## Prevention

Update `features/paywall/plans.test.ts` and `authentication_service/src/api/user/stripe/shared/test.rs`.

## Prior art

None found.
