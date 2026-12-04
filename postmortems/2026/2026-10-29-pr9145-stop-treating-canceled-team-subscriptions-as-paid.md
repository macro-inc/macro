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
source: backfilled
---

# fix(ai-billing): stop treating canceled team subscriptions as paid

[#9145](https://github.com/macro-inc/macro/pull/9145), merged 2026-10-29.

## Symptom

_not recorded_

## Root cause

Members of a team whose subscription was canceled still show as being on the Pro plan, and still get the Pro AI allowance.

When a team subscription is canceled, the Stripe webhook sets `team.paying = false` and removes the members' subscriber roles, but it leaves `team.subscription_id` in place. The AI billing entitlement resolver treated any team with a `subscription_id` as paid, so each member resolved to their seat plan (Premium):

- `GET /auth/ai-billing/summary` reported `tier: premium`, and the web app prefers that tier over license status, so Settings showed "Pro plan".
- Admission went through the same resolver, so canceled members kept the Pro AI allowance.

This has affected every canceled team since the entitlement resolver shipped in #6336.

## Fix

```
before: enterprise || subscription_id.is_some()             -> bill seats through the team
after:  enterprise || (paying && subscription_id.is_some()) -> bill seats through the team
        otherwise                                           -> personal entitlement from roles
```

This is the same rule `TeamService::team_bills_per_seat` already applies in the teams domain. Teams already stuck in the stale state are fixed by this change, so no backfill is needed.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
