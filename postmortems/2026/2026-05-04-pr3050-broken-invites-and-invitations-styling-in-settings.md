---
pr: 3050
title: "fix(teams): broken invites and invitations styling in settings"
date: 2026-05-04
area: "teams"
crates: []
paths:
  - "js/app/packages/app/component/settings/Team.tsx"
severity: user-facing
source: enriched
---

# fix(teams): broken invites and invitations styling in settings

[#3050](https://github.com/macro-inc/macro/pull/3050), merged 2026-05-04.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

`js/app/packages/app/component/settings/Team.tsx` adds spacing between invite row contents and puts invited-user messaging in a padded section. The invitations heading now directly says the user has been invited to a team.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#3014](https://github.com/macro-inc/macro/pull/3014): reworked the Team settings layout that contains the invitation rows.
