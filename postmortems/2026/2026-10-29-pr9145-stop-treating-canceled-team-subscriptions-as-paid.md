---
pr: 9145
title: "fix(ai-billing): stop treating canceled team subscriptions as paid"
date: 2026-10-29
area: "ai-billing"
crates:
  - "ai_billing"
paths:
  - "crates/ai_billing/Cargo.toml"
  - "crates/ai_billing/fixtures/entitlement_teams.sql"
  - "crates/ai_billing/src/outbound/entitlement.rs"
  - "crates/ai_billing/src/outbound/entitlement/test.rs"
  - "tooling/seed_cli/src/entity/scenario/apply.rs"
severity: user-facing
source: enriched
---

# fix(ai-billing): stop treating canceled team subscriptions as paid

[#9145](https://github.com/macro-inc/macro/pull/9145), merged 2026-10-29.

## Symptom

Members of a canceled team subscription still appeared to have Pro and retained its AI allowance.

## Root cause

The entitlement resolver treated a retained `subscription_id` as paid after the cancellation webhook cleared `team.paying`.

## Fix

`ai_billing/src/outbound/entitlement.rs` shares a `team_bills_seats` check that requires paying status with a subscription ID or an enterprise team. Canceled teams fall back to the member's personal entitlement.

## How it was found

_not recorded_

## Prevention

`crates/ai_billing/src/outbound/entitlement/test.rs` covers canceled and active team entitlement cases.

## Prior art

- [#6336](https://github.com/macro-inc/macro/pull/6336): Introduced the team entitlement resolver.
