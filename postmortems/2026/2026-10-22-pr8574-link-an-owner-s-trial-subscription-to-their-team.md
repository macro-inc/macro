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
source: backfilled
---

# fix(teams): link an owner's trial subscription to their team

[#8574](https://github.com/macro-inc/macro/pull/8574), merged 2026-10-22.

## Symptom

_not recorded_

## Root cause

A team created while its owner is on a Pro trial stays a free team: invitees join without Pro and no seats are added. Team creation and the invite/join backfill find the owner's subscription with Stripe's `active` list filter, and Stripe lists `trialing` subscriptions separately. Onboarding hits this whenever someone skips the team step, starts the 30-day trial, and creates or invites a team later. Found while making the invite email plan-aware ([macro-inc/macro#8550](https://github.com/macro-inc/macro/pull/8550)).

## Fix

- `CustomerRepositoryImpl::get_subscription_id_for_customer` lists the customer's uncanceled subscriptions and returns an active one, else a trialing one. Past-due, unpaid and incomplete subscriptions still aren't linked.
- Linking reuses the existing path: `convert_subscription_to_team` adds team metadata, and the subscription webhook already treats `trialing` like `active` for teams (grants member roles, marks the team paying). Seat increments were already allowed during a trial.
- Wiremock tests: a trial is linked when nothing is active, an active subscription wins over a trial, and unpaid or incomplete ones aren't linked. The tests also assert the request no longer filters by status.
- Docs on the port, the premium extractor, and the agent guide's team membership section now say "active or trialing".

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
