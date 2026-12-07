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
source: enriched
---

# fix: temporarily disable AI usage billing

[#6979](https://github.com/macro-inc/macro/pull/6979), merged 2026-09-25.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

The AI billing domain bypasses the allowance gate and makes settlement a no-op, while usage recording continues. The web layout, billing settings, and model selector hide usage-related controls and copy.

## How it was found

_not recorded_

## Prevention

`crates/ai_billing/src/domain/service/test.rs` adds pause coverage and explicitly ignores the legacy settlement tests. The billing and model selector UI tests are updated for the hidden controls.

## Prior art

None found.
