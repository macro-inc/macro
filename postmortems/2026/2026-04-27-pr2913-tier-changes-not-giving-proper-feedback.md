---
pr: 2913
title: "fix(teams): tier changes not giving proper feedback"
date: 2026-04-27
area: "teams"
crates: []
paths:
  - "js/app/packages/app/component/settings/Team.tsx"
  - "js/app/packages/queries/team/members.ts"
severity: user-facing
source: enriched
---

# fix(teams): tier changes not giving proper feedback

[#2913](https://github.com/macro-inc/macro/pull/2913), merged 2026-04-27.

## Symptom

Changing a team member's tier gave little feedback while the request ran. Changing one's own tier left Subscription settings stale.

## Root cause

The control in `Team.tsx` fired a mutation without progress feedback. The mutation in `queries/team/members.ts` lacked an optimistic member update and did not refresh the affected user queries.

## Fix

Wrap `mutateAsync` in `toast.promise` and optimistically update the team member cache with rollback on failure. Invalidate the user info and quota queries when the member is the signed-in user.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
