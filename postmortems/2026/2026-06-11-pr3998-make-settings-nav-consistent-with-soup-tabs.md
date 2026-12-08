---
pr: 3998
title: "fix(mobile): make settings nav consistent with soup tabs"
date: 2026-06-11
area: "mobile"
crates: []
paths:
  - "js/app/packages/app/component/next-soup/soup-view/soup-view-tabs.tsx"
  - "js/app/packages/app/component/settings/Settings.tsx"
  - "js/app/packages/core/component/MobileTabs.tsx"
severity: user-facing
source: enriched
---

# fix(mobile): make settings nav consistent with soup tabs

[#3998](https://github.com/macro-inc/macro/pull/3998), merged 2026-06-11.

## Symptom

Mobile Settings used tabs that looked different from the entity list.

## Root cause

`SettingsPanel` rendered its own `TabsInset` while the entity list kept separate mobile tab behavior.

## Fix

`MobileTabs.tsx` extracts the scrollable tab bar and keeps the active tab visible. Both `Settings.tsx` and `soup-view-tabs.tsx` use it.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
