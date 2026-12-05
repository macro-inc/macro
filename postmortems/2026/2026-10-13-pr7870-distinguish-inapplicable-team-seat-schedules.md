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
source: enriched
---

# fix(billing): distinguish inapplicable team seat schedules

[#7870](https://github.com/macro-inc/macro/pull/7870), merged 2026-10-13.

## Symptom

Unpaid teams or teams without subscriptions could see a seat-plan lookup failure banner.

## Root cause

The team service used an absent `scheduled_seat_plans` for both lookup errors and inapplicable cases. The UI could show the banner before a successful team response.

## Fix

Return an empty map for inapplicable cases and reserve absence for lookup failure in `team_service.rs`. Gate the banner in `Team.tsx` on query success.

## How it was found

_not recorded_

## Prevention

`crates/teams/src/domain/team_service/test.rs` checks the empty map, omitted failure result, and whether a provider lookup is required.

## Prior art

None found.
