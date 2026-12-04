---
pr: 2904
title: "fix(settings): panel stealing focus on splits change"
date: 2026-04-27
area: "settings"
crates: []
paths:
  - "js/app/packages/core/constant/SettingsState.tsx"
severity: user-facing
source: enriched
---

# fix(settings): panel stealing focus on splits change

[#2904](https://github.com/macro-inc/macro/pull/2904), merged 2026-04-27.

## Symptom

A panel could steal focus when the set of splits changed.

## Root cause

`useSettingsState` exposed a plain computed accessor that read split state when consumers called it.

## Fix

`SettingsState.tsx` makes `isOpen` a memo. Consumers observe the open-state result, so a split update that leaves that result unchanged does not trigger them.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
