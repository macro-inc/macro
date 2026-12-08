---
pr: 639
title: "fix: channels in noise tab"
date: 2025-12-15
area: "repo"
crates: []
paths:
  - "js/app/packages/app/component/soupFilters.ts"
severity: user-facing
source: enriched
---

# fix: channels in noise tab

[#639](https://github.com/macro-inc/macro/pull/639), merged 2025-12-15.

## Symptom

Channels appeared in the Noise tab.

## Root cause

`noiseFilter` in `soupFilters.ts` accepted every non-email entity before checking the email-specific criteria.

## Fix

Return `false` for non-email entities in `noiseFilter`. Only emails now reach the remaining Noise tab checks.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
