---
pr: 7752
title: "fix(ai-billing): remove direct usage charges"
date: 2026-10-08
area: "ai-billing"
crates:
  - "ai_billing"
  - "sdk"
  - "web"
paths:
  - "apps/web/src/lib/service-clients/service-auth/generated/client.ts"
  - "apps/web/src/lib/service-clients/service-auth/generated/schemas/autoReloadSnapshot.ts"
  - "apps/web/src/lib/service-clients/service-auth/generated/schemas/updateAutoReloadRequest.ts"
  - "apps/web/src/lib/service-clients/service-auth/generated/schemas/updateAutoReloadRequestMonthlySpendLimitCents.ts"
  - "apps/web/src/lib/service-clients/service-auth/generated/schemas/usageSnapshot.ts"
  - "apps/web/src/lib/service-clients/service-auth/openapi.json"
  - "crates/ai_billing/src/domain/ledger.rs"
  - "crates/ai_billing/src/domain/ledger/test.rs"
  - "crates/ai_billing/src/domain/models.rs"
  - "crates/ai_billing/src/domain/policy.rs"
  - "crates/ai_billing/src/domain/policy/test.rs"
  - "crates/ai_billing/src/domain/ports.rs"
  - "crates/ai_billing/src/domain/service.rs"
  - "crates/ai_billing/src/domain/service/test.rs"
  - "crates/ai_billing/src/inbound/axum_router.rs"
  - "crates/ai_billing/src/outbound/pg_billing_repo.rs"
  - "crates/ai_billing/src/outbound/pg_billing_repo/test.rs"
  - "crates/ai_billing/src/outbound/pg_funding_repo/test.rs"
  - "crates/ai_billing/src/outbound/stripe_gateway.rs"
  - "crates/ai_billing/src/outbound/stripe_gateway/test.rs"
  - "docs/AGENT_GUIDE/ai-chat.md"
  - "docs/AGENT_GUIDE/surfaces.md"
  - "docs/AI_QUOTA_ENFORCEMENT.md"
  - "packages/sdk/generated/auth/sdk.gen.ts"
  - "packages/sdk/generated/auth/types.gen.ts"
  - "packages/sdk/specs/auth.json"
severity: user-facing
source: enriched
---

# fix(ai-billing): remove direct usage charges

[#7752](https://github.com/macro-inc/macro/pull/7752), merged 2026-10-08.

## Symptom

A payer who exhausted prepaid credit or automatic reload budget could receive a separate direct usage invoice.

## Root cause

Billing settlement could fall back to a postpaid charge, and the quota ledger counted legacy overage room as usage headroom.

## Fix

`ai_billing` removes direct charge creation and retry from settlement and disables postpaid funding in new authorizations. `ledger.rs` excludes legacy overage room from quota headroom, leaving additional usage funded through credits and automatic reloads.

## How it was found

_not recorded_

## Prevention

`crates/ai_billing/src/domain/ledger/test.rs` verifies legacy overage room is excluded. The domain, PostgreSQL funding, and Stripe gateway tests update coverage for prepaid settlement and refusal of direct charges.

## Prior art

None found.
