---
pr: 40
title: "fix[hotkeys]: add runWithInputFocused arg to relevant hotkeys"
date: 2025-11-10
area: "unknown"
crates: []
paths:
  - "js/app/packages/app/component/GlobalHotkeys.tsx"
severity: user-facing
source: backfilled
---

# fix[hotkeys]: add runWithInputFocused arg to relevant hotkeys

[#40](https://github.com/macro-inc/macro/pull/40), merged 2025-11-10.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Some of the hotkeys were missing `runWithInputFocused` arguments, and so were not always appearing in the Command Menu, e.g. `Change theme`

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
