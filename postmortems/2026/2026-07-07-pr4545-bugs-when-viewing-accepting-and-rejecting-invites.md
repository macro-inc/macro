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
source: backfilled
---

# fix(teams): bugs when viewing, accepting, and rejecting invites

[#4545](https://github.com/macro-inc/macro/pull/4545), merged 2026-07-07.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

- Fixes id showing on invite view instead of name/email
- Fixes transition to wrong view before accept/reject finish. This was caused by the optimistic update, removed now.
- Removes requirement for being on a paid plan to accept a team invite
- Possibly fixes "Change email" button on login page

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
