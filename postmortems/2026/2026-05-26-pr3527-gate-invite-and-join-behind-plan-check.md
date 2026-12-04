---
pr: 3527
title: "fix(teams): gate invite and join behind plan check"
date: 2026-05-26
area: "teams"
crates: []
paths:
  - "js/app/packages/app/component/settings/Team.tsx"
severity: user-facing
source: enriched
---

# fix(teams): gate invite and join behind plan check

[#3527](https://github.com/macro-inc/macro/pull/3527), merged 2026-05-26.

## Symptom

Users on a free plan could reach team invite or join actions under the new pricing flow.

## Root cause

The team settings actions lacked a check that combined the new pricing flag with paid access.

## Fix

Add `useRequiresPaidUpgrade` in `Team.tsx`. Route invitation acceptance to the paywall when an upgrade is needed and gate member invitation controls.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
