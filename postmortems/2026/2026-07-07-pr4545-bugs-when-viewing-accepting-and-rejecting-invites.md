---
pr: 4545
title: "fix(teams): bugs when viewing, accepting, and rejecting invites"
date: 2026-07-07
area: "teams"
crates: []
paths:
  - "js/app/packages/app/component/TeamInviteAcceptance.tsx"
  - "js/app/packages/app/component/auth/EmailForm.tsx"
  - "js/app/packages/app/component/settings/Team.tsx"
  - "js/app/packages/queries/team/invitations.ts"
  - "js/app/packages/queries/team/keys.ts"
  - "js/app/packages/queries/team/teams.ts"
severity: user-facing
source: enriched
---

# fix(teams): bugs when viewing, accepting, and rejecting invites

[#4545](https://github.com/macro-inc/macro/pull/4545), merged 2026-07-07.

## Symptom

An invite rendered the inviter's raw ID, and accepting or rejecting could navigate to the wrong view before completion. Accepting also required a paid plan.

## Root cause

The invitation view rendered its ID prop directly, and the optimistic mutation changed the invite state before the request completed.

## Fix

Resolve the inviter's display name in `TeamInviteAcceptance.tsx`. Remove the optimistic transition and the paid-plan requirement for accepting an invite.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
