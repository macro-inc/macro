---
pr: 2379
title: "fix[mobile]: soup tabs don't slide"
date: 2026-04-06
area: "unknown"
crates: []
paths:
  - "js/app/packages/app/component/next-soup/soup-view/soup-view-tabs.tsx"
  - "js/app/packages/core/component/Tabs.tsx"
severity: user-facing
source: enriched
---

# fix[mobile]: soup tabs don't slide

[#2379](https://github.com/macro-inc/macro/pull/2379), merged 2026-04-06.

## Symptom

The mobile entity-list tab indicator did not slide between selections.

## Root cause

`MobileViewTabs` used its own scroll-position state and tab layout.

## Fix

`soup-view-tabs.tsx` switches the mobile list tabs to shared tab controls. `Tabs.tsx` makes the indicator position configurable and animates its horizontal position and width.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
