---
pr: 4576
title: "fix(mobile): fix dark mode chrome"
date: 2026-07-07
area: "mobile"
crates: []
paths:
  - "js/app/packages/ui/components/Layer.tsx"
severity: user-facing
source: enriched
---

# fix(mobile): fix dark mode chrome

[#4576](https://github.com/macro-inc/macro/pull/4576), merged 2026-07-07.

## Symptom

_not recorded_

## Root cause

`Layer` did not provide a local value for the chrome color token.

## Fix

`Layer.tsx` sets `--color-chrome` from the theme's chrome token or a blend of menu and active colors.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
