---
pr: 7870
title: "fix(billing): distinguish inapplicable team seat schedules"
date: 2026-10-13
area: "billing"
crates:
  - "sdk"
  - "teams"
  - "web"
paths:
  - "apps/web/src/features/settings/Team.tsx"
  - "apps/web/src/lib/service-clients/service-auth/generated/schemas/teamWithMembers.ts"
  - "apps/web/src/lib/service-clients/service-auth/generated/schemas/teamWithMembersScheduledSeatPlans.ts"
  - "apps/web/src/lib/service-clients/service-auth/generated/schemas/teamWithMembersScheduledSeatPlansAnyOf.ts"
  - "apps/web/src/lib/service-clients/service-auth/openapi.json"
  - "crates/teams/src/domain/model.rs"
  - "crates/teams/src/domain/team_service.rs"
  - "crates/teams/src/domain/team_service/test.rs"
  - "docs/AGENT_GUIDE/surfaces.md"
  - "packages/sdk/generated/auth/types.gen.ts"
  - "packages/sdk/specs/auth.json"
severity: user-facing
source: backfilled
---

# fix(billing): distinguish inapplicable team seat schedules

[#7870](https://github.com/macro-inc/macro/pull/7870), merged 2026-10-13.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Unpaid teams and teams without subscriptions could show “Couldn't load scheduled plan changes” even though there was nothing to look up. `get_team` now returns an empty `scheduled_seat_plans` map for non-applicable cases and reserves an omitted field for lookup failures. Team settings waits for a successful team response before showing the retry banner.

Keep the existing API shape and billing-manager authorization. Eligibility and response policy remain in the team domain service; no provider call is added for non-applicable cases.

Validation: all 266 teams tests, both seat-plan UI tests, web/SDK typechecks, the generated API consistency check, and `just check` passed. The regression verifies serialized empty maps versus omitted failure results and provider-call gating. Chromium exercised the actual production banner markup with empty results, lookup failure, retry recovery, and loading. API documentation and generated clients were regenerated.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
