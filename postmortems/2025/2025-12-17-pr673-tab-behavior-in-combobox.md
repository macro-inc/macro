---
pr: 673
title: "fix: tab behavior in combobox"
date: 2025-12-17
area: "repo"
crates: []
paths:
  - "js/app/packages/core/component/RecipientSelector.tsx"
severity: user-facing
source: enriched
---

# fix: tab behavior in combobox

[#673](https://github.com/macro-inc/macro/pull/673), merged 2025-12-17.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Import and use the combobox context in the recipient selector change in `js/app/packages/core/component/RecipientSelector.tsx`. The patch also reworks the selected-option renderer.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#488](https://github.com/macro-inc/macro/pull/488): changed keyboard focus on the first option in the same recipient selector.
