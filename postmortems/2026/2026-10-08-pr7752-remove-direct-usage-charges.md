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
source: backfilled
---

# fix(ai-billing): remove direct usage charges

[#7752](https://github.com/macro-inc/macro/pull/7752), merged 2026-10-08.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

When a payer exhausted prepaid credits or the automatic reload budget, settlement could fall back to a separate direct usage invoice. Extra usage now uses prepaid credits exclusively: failed, declined, or budget-limited reloads leave usage uncovered, and quota enforcement blocks further unfunded requests. Legacy overage caps no longer provide allowance headroom, and new V1 funding authorizations disable postpaid funding.

Reject the retired direct-billing opt-in and Stripe invoice creation/payment path, and stop settlement from reserving or retrying direct charges. Preserve existing automatic reload opt-ins, reload payment/retry behavior, and historical invoice webhook accounting. Billing policy and payer authorization remain in the domain service; hexagonal boundaries were checked.

Validation:
- `cargo test -p ai_billing -- --test-threads=4`: 233 tests passed inside Nix against an isolated migrated local PostgreSQL database, with `SQLX_OFFLINE` unset.
- `just check` and `git diff --check` passed.
- Browser smoke testing was not run.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
