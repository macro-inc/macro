---
pr: 10148
title: "fix(teams): drop the owner's personal Pro role when the team lapses"
date: 2026-11-09
area: "teams"
crates:
  - "teams"
paths:
  - "crates/teams/AGENTS.md"
  - "crates/teams/src/domain/team_repo.rs"
  - "crates/teams/src/domain/team_service.rs"
  - "crates/teams/src/domain/team_service/test.rs"
severity: user-facing
source: backfilled
---

# fix(teams): drop the owner's personal Pro role when the team lapses

[#10148](https://github.com/macro-inc/macro/pull/10148), merged 2026-11-09.

## Symptom

_not recorded_

## Root cause

Owners who bought Pro personally and then created or linked a team stayed on Pro after that
subscription was canceled or stopped paying. The app kept showing the Pro plan as current and kept
unlocking Pro features and the Pro AI allowance.

Creating or linking a team moves the owner's personal subscription onto the team (it writes
`team_id` into the subscription's metadata). From then on, every webhook for that subscription takes
the team path. When the subscription lapses, the team path removes only `team_subscriber` and the
seat-tier roles. It never removes `professional_subscriber`, which the personal checkout granted.
That one role is enough for `licenseStatus: active` and the `premium` tier, and every plan surface
reads one of those two.

Task: https://macro.com/app/task/01a1c0ea-feac-7edf-b03b-b806cc59aca1

## Fix

```
team subscription canceled / past_due / unpaid / paused / incomplete(_expired)
  └─ revoke_permissions_for_team_members(team)
       ├─ every member: remove team_subscriber + seat-tier roles      (unchanged)
       └─ owner: any active or trialing subscription on their Stripe customer?
            ├─ yes → keep professional_subscriber   (span: owner_personal_role=kept)
            └─ no  → remove professional_subscriber (span: owner_personal_role=removed)
```

The owner keeps the role while any subscription on their customer is live:
- **Another subscription:** it still pays for Pro.
- **The team's own:** its lapse event arrived after it was paid again. Stripe doesn't guarantee
  event order, so a stale failure leaves the owner's personal role alone, as before.

On a real lapse the team's subscription is no longer active or trialing, so only another
subscription keeps the role. If the lookup fails, revocation fails too and the webhook retries. The
member removals before it are idempotent.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
