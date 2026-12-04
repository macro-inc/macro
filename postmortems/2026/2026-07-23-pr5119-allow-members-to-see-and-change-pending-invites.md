---
pr: 5119
title: "fix(teams): allow members to see and change pending invites"
date: 2026-07-23
area: "teams"
crates:
  - "web"
paths:
  - "apps/web/src/features/settings/Team.tsx"
severity: user-facing
source: enriched
---

# fix(teams): allow members to see and change pending invites

[#5119](https://github.com/macro-inc/macro/pull/5119), merged 2026-07-23.

## Symptom

Team members could not see or change pending invites even when non-admin invites were allowed.

## Root cause

`TeamManagement` and `InviteRow` in `Team.tsx` gated invite visibility and actions on owner status alone.

## Fix

`Team.tsx` shows existing invites when the viewer is an owner or non-admin invites are allowed. It passes the same condition to `InviteRow` as `canChange`.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
