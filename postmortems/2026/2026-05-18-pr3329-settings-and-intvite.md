---
pr: 3329
title: "fix(ui): settings and intvite"
date: 2026-05-18
area: "ui"
crates: []
paths:
  - "js/app/packages/app/component/app-sidebar/sidebar.tsx"
  - "js/app/packages/core/constant/SettingsState.tsx"
severity: user-facing
source: enriched
---

# fix(ui): settings and intvite

[#3329](https://github.com/macro-inc/macro/pull/3329), merged 2026-05-18.

## Symptom

Using the Settings action while the split was already open did not bring it into focus.

## Root cause

In `core/constant/SettingsState.tsx`, `useSettingsState` returned early when Settings was already open.

## Fix

Open Settings through `openWithSplit` with activation enabled. Remove the separate Invite action from `app-sidebar/sidebar.tsx`.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
