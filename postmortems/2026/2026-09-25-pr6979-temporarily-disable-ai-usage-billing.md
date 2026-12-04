---
pr: 6979
title: "fix: temporarily disable AI usage billing"
date: 2026-09-25
area: "repo"
crates:
  - "ai_billing"
  - "web"
paths:
  - "apps/web/src/components/app/Layout.tsx"
  - "apps/web/src/features/paywall/plans.ts"
  - "apps/web/src/features/settings/Billing.test.tsx"
  - "apps/web/src/features/settings/Billing.tsx"
  - "apps/web/src/lib/core/component/AI/component/input/ModelSelector.test.tsx"
  - "apps/web/src/lib/core/component/AI/component/input/ModelSelector.tsx"
  - "crates/ai_billing/src/domain/service.rs"
  - "crates/ai_billing/src/domain/service/test.rs"
  - "crates/ai_billing/src/outbound/settling_recorder.rs"
  - "docs/AGENT_GUIDE/ai-chat.md"
  - "docs/AGENT_GUIDE/surfaces.md"
severity: user-facing
source: backfilled
---

# fix: temporarily disable AI usage billing

[#6979](https://github.com/macro-inc/macro/pull/6979), merged 2026-09-25.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

- Temporarily comment out AI usage meters, credit/overage controls, out-of-credit dialogs, model usage multipliers, and usage-billing promotional copy. Keep normal subscription management and paid-model access.
- Bypass the AI allowance gate and make settlement a no-op centrally, including summary/settings/purchase/internal callers. Stop usage recorders from requesting settlement while preserving usage recording and retries.
- Preserve the original code for re-enabling. Keep the 13 legacy gate/settlement tests as explicitly ignored and add regression coverage for the pause; update app agent guides.

## How it was found

_not recorded_

## Prevention

- `just check` passed (existing service-client import warning in Billing.tsx).
- `bun run type-check` passed in `apps/web`.
- Targeted frontend tests: 24 passed, 1 existing todo (Billing, AiUsage, ModelSelector, model constants).
- `env -u SQLX_OFFLINE cargo test -p ai_billing -- --skip outbound::`: 34 passed, 13 intentionally ignored.
- Full `cargo test -p ai_billing` attempted: 14 DB-backed tests blocked by missing `DATABASE_URL`.
- Browser verification attempted: frontend dev startup blocked by missing `wasm-pack` while rebuilding cache WASM; Nix is unavailable in this environment.
- Hexagonal boundary checked: billing policy stays in the domain service; existing authorization and adapter boundaries are unchanged.

## Prior art

_not recorded_
