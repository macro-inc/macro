---
pr: 2807
title: "fix(ui): fix settings tabs being in wrong location on desktop."
date: 2026-04-23
area: "ui"
crates: []
paths:
  - "js/app/packages/app/component/settings/Settings.tsx"
severity: user-facing
source: enriched
---

# fix(ui): fix settings tabs being in wrong location on desktop.

[#2807](https://github.com/macro-inc/macro/pull/2807), merged 2026-04-23.

## Symptom

The settings tabs appeared in the wrong location on mobile.

## Root cause

_not recorded_

## Fix

Update `SettingsPanel` in `Settings.tsx` with mobile-specific handling. Extract the Escape and tab-navigation handlers while retaining wraparound navigation.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#2790](https://github.com/macro-inc/macro/pull/2790): changed how the settings view is laid out on mobile.
