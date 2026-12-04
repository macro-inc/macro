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
source: backfilled
---

# fix(teams): tier changes not giving proper feedback

[#2913](https://github.com/macro-inc/macro/pull/2913), merged 2026-04-27.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

This PR updates the tier change to display toasts using `toast.promise` and apply an optimistic update because the backend request takes a while to complete. Also, this fixes an issue where changing your own tier wasn't reflecting in the subscription tab of settings

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
