---
pr: 638
title: "fix[email]: send button improvements"
date: 2025-12-15
area: "unknown"
crates: []
paths:
  - "js/app/packages/block-email/component/BaseInput.tsx"
  - "js/app/packages/core/component/Hotkey.tsx"
  - "js/app/packages/core/component/Menu.tsx"
severity: user-facing
source: backfilled
---

# fix[email]: send button improvements

[#638](https://github.com/macro-inc/macro/pull/638), merged 2025-12-15.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Add hotkey for sending without marking done. 
Revert to shorter `Send + ✓`, instead of `Send + done ✓`. I also think this is slightly clearer?

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
