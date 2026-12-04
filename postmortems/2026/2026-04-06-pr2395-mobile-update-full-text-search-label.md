---
pr: 2395
title: "fix[mobile]: update full text search label"
date: 2026-04-06
area: "unknown"
crates: []
paths:
  - "js/app/packages/app/component/mobile/MobileSearch.tsx"
severity: user-facing
source: enriched
---

# fix[mobile]: update full text search label

[#2395](https://github.com/macro-inc/macro/pull/2395), merged 2026-04-06.

## Symptom

Mobile Search labeled the full-text action “Search.”

## Root cause

The action in `MobileSearch.tsx` used a generic label in `ResultsContainer`.

## Fix

Change the label to “Full-text search for” in `ResultsContainer`. Keep appending the current query when one is present.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
