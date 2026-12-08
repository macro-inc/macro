---
pr: 4209
title: "fix(ios): add payment back to settings"
date: 2026-06-18
area: "ios"
crates: []
paths:
  - "js/app/packages/app/component/settings/Account.tsx"
  - "js/app/packages/core/auth/license.ts"
severity: user-facing
source: enriched
---

# fix(ios): add payment back to settings

[#4209](https://github.com/macro-inc/macro/pull/4209), merged 2026-06-18.

## Symptom

The payment section was missing or misplaced in Account settings.

## Root cause

`Account` placed the permission-gated payment content in `Panel.Toolbar`, and the license hook treated native mobile as having paid access unconditionally.

## Fix

`Account.tsx` moves payment into the scrollable settings body. `license.ts` removes the native-mobile shortcut so paid access follows license state.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
