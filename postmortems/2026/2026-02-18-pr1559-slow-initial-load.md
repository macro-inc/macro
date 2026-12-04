---
pr: 1559
title: "fix(soup): slow initial load"
date: 2026-02-18
area: "soup"
crates: []
paths:
  - "js/app/packages/app/component/next-soup/soup-view/create-search-state.ts"
  - "js/app/packages/app/component/next-soup/soup-view/soup-view.tsx"
  - "js/app/packages/app/component/settings/SettingsWrapper.tsx"
  - "js/app/packages/core/component/LexicalMarkdown/component/menu/MentionsMenu.tsx"
severity: user-facing
source: backfilled
---

# fix(soup): slow initial load

[#1559](https://github.com/macro-inc/macro/pull/1559), merged 2026-02-18.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

- Hides the mentions menu and the settings panel when they're not open. This prevents doing extra work or creating queries that won't be used immediately
- Adds suspense around soup chat input because it was causing the soup view list to be blocked while it loaded history
- Reduces the fetch limit

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
