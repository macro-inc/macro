---
pr: 3553
title: "fix(settings): name change not working"
date: 2026-05-26
area: "settings"
crates: []
paths:
  - "js/app/packages/app/component/settings/Account.tsx"
severity: user-facing
source: enriched
---

# fix(settings): name change not working

[#3553](https://github.com/macro-inc/macro/pull/3553), merged 2026-05-26.

## Symptom

Changing the account name could fail to save when the input lost focus.

## Root cause

`NameInput` in `Account.tsx` cleared its focused state before calling `commit()` in `onBlur`.

## Fix

The blur handler commits the name first. It clears the focused state after submitting the edit.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
