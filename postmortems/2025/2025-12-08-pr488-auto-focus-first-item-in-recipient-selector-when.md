---
pr: 488
title: "fix: Auto focus first item in recipient selector when typing and mount"
date: 2025-12-08
area: "repo"
crates: []
paths:
  - "js/app/packages/core/component/RecipientSelector.tsx"
severity: user-facing
source: backfilled
---

# fix: Auto focus first item in recipient selector when typing and mount

[#488](https://github.com/macro-inc/macro/pull/488), merged 2025-12-08.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Uses the undocumented `autoFocus` property for the list box to handle focusing the first item on mount. For focusing the first item after typing, we can send the `keydown` event manually to the listbox which will call Kobalte's internal systems to update their state and produce the desired output.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
