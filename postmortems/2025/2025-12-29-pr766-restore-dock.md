---
pr: 766
title: "fix: restore dock"
date: 2025-12-29
area: "repo"
crates: []
paths:
  - "js/app/packages/app/component/Layout.tsx"
severity: user-facing
source: enriched
---

# fix: restore dock

[#766](https://github.com/macro-inc/macro/pull/766), merged 2025-12-29.

## Symptom

The dock was absent from the app layout.

## Root cause

`Layout.tsx` did not render `Dock`.

## Fix

Import and mount `Dock` in `Layout.tsx`. Gate it with `isNativeMobilePlatform` so it appears outside the native mobile app.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
