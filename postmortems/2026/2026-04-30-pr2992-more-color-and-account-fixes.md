---
pr: 2992
title: "fix(ui): more color and account fixes"
date: 2026-04-30
area: "ui"
crates: []
paths:
  - "js/app/packages/app/component/settings/Account.tsx"
  - "js/app/packages/theme/constants.ts"
  - "js/app/packages/ui/components/Button.tsx"
severity: user-facing
source: enriched
---

# fix(ui): more color and account fixes

[#2992](https://github.com/macro-inc/macro/pull/2992), merged 2026-04-30.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

`Account.tsx` switches account actions to the shared `Button`. `Button.tsx` adds optional theme depth through `Layer`, and `theme/constants.ts` updates default palette lightness values.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
