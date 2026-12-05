---
pr: 5435
title: "fix(teams): improve ux for team invite when already on a team"
date: 2026-08-05
area: "teams"
crates:
  - "web"
paths:
  - "apps/web/src/features/team-invitations/TeamInviteAcceptance.tsx"
  - "apps/web/src/lib/queries/team/teams.ts"
severity: user-facing
source: enriched
---

# fix(teams): improve ux for team invite when already on a team

[#5435](https://github.com/macro-inc/macro/pull/5435), merged 2026-08-05.

## Symptom

Opening a team invitation could show “Invite Not Found” even when the signed-in user had already joined a team.

## Root cause

`TeamInviteAcceptance.tsx` used the missing-invite branch without looking up existing membership after invitations had loaded.

## Fix

`useCurrentTeamQuery` accepts an enable condition. The invitation screen runs it for a signed-in user only after a successful invitation lookup finds no match and displays the existing team when found.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
