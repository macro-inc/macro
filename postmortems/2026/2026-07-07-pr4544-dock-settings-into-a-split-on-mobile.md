---
pr: 4544
title: "fix(settings): dock settings into a split on mobile"
date: 2026-07-07
area: "settings"
crates: []
paths:
  - "js/app/packages/app/component/settings/SettingsRoute.tsx"
  - "js/app/packages/app/component/split-layout/layoutManager.ts"
  - "js/app/packages/core/constant/SettingsState.tsx"
severity: user-facing
source: enriched
---

# fix(settings): dock settings into a split on mobile

[#4544](https://github.com/macro-inc/macro/pull/4544), merged 2026-07-07.

## Symptom

Opening Settings on mobile removed the split back button and swipe-back gesture, leaving users without the usual way to exit.

## Root cause

The new fullscreen Settings route used desktop-only exit controls. A serialized Settings tab URL also routed mobile back to the full-page component.

## Fix

Open Settings in a split on mobile and serialize it as `component/settings` in `layoutManager.ts`. Redirect mobile requests in `SettingsRoute.tsx` to the split while carrying over the selected tab.

## How it was found

_not recorded_

## Prevention

The PR body records a manual mobile-emulation check of opening, returning to the prior view, and deep-linking to a Settings tab.

## Prior art

- [#4522](https://github.com/macro-inc/macro/pull/4522): Introduced the fullscreen Settings route that removed mobile split navigation.
