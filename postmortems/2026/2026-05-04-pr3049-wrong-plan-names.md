---
pr: 3049
title: "fix(teams): Wrong plan names"
date: 2026-05-04
area: "teams"
crates: []
paths:
  - "js/app/packages/app/component/settings/Team.tsx"
severity: user-facing
source: enriched
---

# fix(teams): Wrong plan names

[#3049](https://github.com/macro-inc/macro/pull/3049), merged 2026-05-04.

## Symptom

Team Settings showed internal tier names where users expected numbered plan levels.

## Root cause

`TierOption` values in `settings/Team.tsx` used the internal names as their display labels and had no descriptions.

## Fix

Label the existing tier values Level 1 through Level 3. Derive each description from the plan's agent, tool-call, and storage features and display it in `TierSelect`.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
