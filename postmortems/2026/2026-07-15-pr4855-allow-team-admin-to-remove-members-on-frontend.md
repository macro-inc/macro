---
pr: 4855
title: "fix(teams): allow team admin to remove members on frontend"
date: 2026-07-15
area: "teams"
crates:
  - "web"
paths:
  - "apps/web/src/features/settings/Team.tsx"
  - "apps/web/src/features/settings/teamMemberPermissions.test.ts"
  - "apps/web/src/features/settings/teamMemberPermissions.ts"
severity: user-facing
source: enriched
---

# fix(teams): allow team admin to remove members on frontend

[#4855](https://github.com/macro-inc/macro/pull/4855), merged 2026-07-15.

## Symptom

Team admins could not remove members through Team settings.

## Root cause

`MemberRow` in `Team.tsx` showed its removal controls only to the owner.

## Fix

`teamMemberPermissions.ts` lets admins and owners manage removals and protects the owner and the acting user from removal. `Team.tsx` uses that permission for the controls and target check.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/settings/teamMemberPermissions.test.ts` checks eligible roles, protected targets, and the case where the acting user ID is unavailable.

## Prior art

None found.
