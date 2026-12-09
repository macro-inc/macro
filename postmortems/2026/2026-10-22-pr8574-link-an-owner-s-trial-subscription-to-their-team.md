---
pr: 8574
title: "fix(teams): link an owner's trial subscription to their team"
date: 2026-10-22
area: "teams"
crates:
  - "teams"
paths:
  - "crates/teams/src/domain/customer_repo.rs"
  - "crates/teams/src/domain/model.rs"
  - "crates/teams/src/domain/team_repo.rs"
  - "crates/teams/src/inbound/axum_router/premium_user.rs"
  - "crates/teams/src/outbound/customer_repo.rs"
  - "crates/teams/src/outbound/customer_repo/test.rs"
  - "docs/agent-guide/settings.md"
severity: user-facing
source: enriched
---

# fix(teams): link an owner's trial subscription to their team

[#8574](https://github.com/macro-inc/macro/pull/8574), merged 2026-10-22.

## Symptom

A team created during its owner's Pro trial could stay free, so invited users did not receive Pro or add seats.

## Root cause

`get_subscription_id_for_customer` queried active subscriptions only, missing trialing subscriptions.

## Fix

In the team customer repository, prefer the active subscription and fall back to a trialing one. The existing lookup can now supply the subscription for team creation and invite flows during a trial.

## How it was found

The issue surfaced while making invitation email plan-aware.

## Prevention

Added trial fallback and active precedence tests in `teams/src/outbound/customer_repo/test.rs`.

## Prior art

None found.
