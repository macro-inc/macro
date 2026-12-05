---
pr: 3062
title: "fix(ui): settings dropdown"
date: 2026-05-05
area: "ui"
crates: []
paths:
  - "js/app/packages/app/component/next-soup/soup-view/filters-bar/search-operator-autocomplete.tsx"
  - "js/app/packages/app/component/next-soup/soup-view/soup-view-tabs.tsx"
  - "js/app/packages/app/component/settings/Settings.tsx"
  - "js/app/packages/channel/Call/CallOverlay.tsx"
severity: user-facing
source: enriched
---

# fix(ui): settings dropdown

[#3062](https://github.com/macro-inc/macro/pull/3062), merged 2026-05-05.

## Symptom

_not recorded_

## Root cause

The settings header rendered the full tab strip without a collapsed version.

## Fix

Wrap the tab strip in `CollapsibleHeaderItem` in `Settings.tsx`. Provide a dropdown for choosing a settings tab when space is constrained.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
