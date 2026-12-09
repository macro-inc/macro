---
pr: 2303
title: "fix(settings): use base theme for GitHub enable button"
date: 2026-03-31
area: "settings"
crates: []
paths:
  - "js/app/packages/app/component/settings/Account.tsx"
severity: user-facing
source: enriched
---

# fix(settings): use base theme for GitHub enable button

[#2303](https://github.com/macro-inc/macro/pull/2303), merged 2026-03-31.

## Symptom

The GitHub Enable button in Account settings used an accent color while the adjacent integration and notification controls used the base theme.

## Root cause

The GitHub button in `settings/Account.tsx` explicitly used `theme="accent"`.

## Fix

Switch the Enable button to `theme="base"` in `Account`. This gives it the same button theme as those neighboring controls.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
